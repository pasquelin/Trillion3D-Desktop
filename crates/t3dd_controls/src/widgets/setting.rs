//! The line of a setting in a window of settings: on its head its name (after the place of a mark
//! of a change not yet applied, kept whether drawn or not), after the name a glyph (the lock of a
//! setting only an administrator writes) and the tag of the level its value comes from
//! ([`super::Tag`]), its control, and the button that puts back the default at the end (a
//! [`super::ResetButton`] at [`SettingLine::reset`], drawn by [`super::ResetButton::draw_in_window`]:
//! nothing while the value is its default); the words that explain it a gap under the head, across
//! the line; its technical name in small right under them, the one a terminal types, the bounds of
//! its value at the end of that row; the control of several values a gap under them, across the line
//! ([`SettingLine::body`]); its note a gap
//! under them, a line that acts ([`super::ActionLine`]) at [`SettingLine::note`], across the line,
//! its button ending under the button of the end of the line; a rule of the raised surface under
//! the line, a space of 12 points above and under it.
//!
//! A line is laid once ([`SettingLine::lay`]: its parts and its height) and kept by the window
//! until the width of its lines or its words change; placed at each scroll by
//! [`SettingLine::at`], which moves the parts without measuring anything again. The line lays and
//! writes all its words: the window that places it never does.

use super::{ActionLine, ActionWords, Glyph, Look, Rect, Tag, Words};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{PERMILLE, centred_in};
use crate::text::{Cut, Style, Text};

/// Fixed (chart): the words of the technical name of a setting, in small under the words that
/// explain it: 10 points, monospace, as a readout (a name of code, as the web editor writes one).
const TECHNICAL_NAME: Style = Style::Readout;

/// What a line of setting writes besides its control: given at its laying and at each drawing,
/// kept by the caller with its line (the words of the language of the interface, the state of the
/// value), never copied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SettingWords<'a> {
    /// The name.
    pub name: &'a str,
    /// The words that explain, under the name (none when empty).
    pub help: &'a str,
    /// The technical name, in small under the words that explain: the one a terminal types (none
    /// when empty).
    pub technical: &'a str,
    /// The bounds of the value, in small at the end of the row of the technical name, under the
    /// control (none when empty).
    pub bounds: &'a str,
    /// The height of a control that lies under the words, across the line: that of several values
    /// (none when zero, the control being at the end of the head).
    pub body: i64,
    /// The glyph after the name, muted: the lock of a setting only an administrator writes.
    pub glyph: Option<Icon>,
    /// The tag after the name and its glyph: the level the value comes from, and the ink of its
    /// words.
    pub level: Option<(&'a str, Pixel)>,
    /// The note of the line: a line that acts, a sentence of a state wrapped on its lines and its
    /// button.
    pub note: Option<ActionWords<'a>>,
}

/// Where the parts of a line of setting lie. A part the line does not show is empty (no width or
/// no height), where it would start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingLine {
    /// The column of the name: the place of the mark, the name, its glyph and its tag.
    pub label: Rect,
    /// The name, after the place of the mark, no wider than the room its glyph and its tag leave.
    pub name: Rect,
    /// The glyph after the name; empty when it does not fit whole in the column of the name.
    pub glyph: Rect,
    /// The tag of the level, after the name and its glyph.
    pub level: Rect,
    /// The words that explain, under the name (as wide as the room before the control; no height
    /// without words).
    pub help: Rect,
    /// The technical name, right under the words that explain.
    pub technical: Rect,
    /// The bounds of the value, at the end of the row of the technical name, under the control.
    pub bounds: Rect,
    /// The control of several values, under the words, across the line.
    pub body: Rect,
    /// The row of the note, a line that acts ([`ActionLine`]), from the start of the line to the
    /// end of the button of the default.
    pub note: Rect,
    /// The control.
    pub control: Rect,
    /// The button that puts back the default.
    pub reset: Rect,
    /// The whole line, its rule at its bottom: its height is the height of the line.
    pub row: Rect,
}

impl SettingLine {
    /// The parts of a line `width` pixels wide showing `words`, its top left at (0, 0), and its
    /// height (that of [`Self::row`]): the one laying of a line of setting, which measures its
    /// words. On its head the name in the middle of the height of a control, no wider than the room
    /// its glyph and its tag leave after it in its column, the glyph and the tag in the middle of
    /// the head, the control, the button of the default at the end; under it, a gap below, the
    /// words that explain, across the line (no wider than a legend); the technical name right
    /// under them; the note a gap under them, wrapped within the width of the line.
    pub fn lay(text: &Text, look: &Look, width: i64, words: &SettingWords<'_>) -> Self {
        let inner = Rect::new(0, look.setting_padding, width, 0);
        let head = look.control.max(text.line_height(look.setting_style));
        let column = inner.w * look.setting_share / PERMILLE;
        let side = look.window_button;
        let reset = Rect::new(
            inner.right() - side,
            centred_in(inner.y, head, side),
            side,
            side,
        );
        let control_x = inner.x + column + look.gap;
        let line = text.line_height(look.setting_style);
        let label = Rect::new(inner.x, centred_in(inner.y, head, line), column, line);
        let (name, glyph, level) = Self::lay_head(text, look, (label, inner.y, head), words);
        let first = inner.y + head + look.gap;
        let across = inner.w.min(look.legend_width);
        // No sentence, no height: an empty part where the sentence would start.
        let (help, mut bottom) = if words.help.is_empty() {
            (Rect::new(inner.x, first, across, 0), inner.y + head)
        } else {
            let help = Rect::new(inner.x, first, across, text.line_height(look.caption.1));
            (help, help.bottom())
        };
        let mut bounds = Rect::new(inner.x, bottom, 0, 0);
        let technical = if words.technical.is_empty() && words.bounds.is_empty() {
            Rect::new(inner.x, bottom, across, 0)
        } else {
            let top = if words.help.is_empty() { first } else { bottom };
            let row = Rect::new(inner.x, top, across, text.line_height(TECHNICAL_NAME));
            bottom = row.bottom();
            if words.bounds.is_empty() {
                row
            } else {
                // The bounds whole under the control, the technical name in what they leave.
                let end = reset.x - look.gap;
                let width = text.width(TECHNICAL_NAME, words.bounds);
                let start = (end - width).max(inner.x);
                bounds = Rect::new(start, top, (end - start).max(0), row.h);
                Rect {
                    w: across.min(start - look.gap - inner.x).max(0),
                    ..row
                }
            }
        };
        let body = if words.body > 0 {
            let width = (reset.x - look.gap - inner.x).max(0);
            let body = Rect::new(inner.x, bottom + look.gap, width, words.body);
            bottom = body.bottom();
            body
        } else {
            Rect::new(inner.x, bottom, 0, 0)
        };
        let note = match &words.note {
            Some(said) => {
                let width = (reset.right() - inner.x).max(0);
                let height = ActionLine::height(text, look, width, said);
                let note = Rect::new(inner.x, bottom + look.gap, width, height);
                bottom = note.bottom();
                note
            }
            None => Rect::new(inner.x, bottom, 0, 0),
        };
        Self {
            label,
            name,
            glyph,
            level,
            help,
            technical,
            bounds,
            body,
            note,
            control: Rect::new(
                control_x,
                centred_in(inner.y, head, look.control),
                (reset.x - look.gap - control_x).max(0),
                look.control,
            ),
            reset,
            row: Rect::new(0, 0, width, bottom + look.setting_padding),
        }
    }

    /// The same parts, the top left of the line at `at`: nothing measured again.
    pub fn at(&self, (x, y): (i64, i64)) -> Self {
        let (dx, dy) = (x - self.row.x, y - self.row.y);
        let moved = |part: Rect| Rect::new(part.x + dx, part.y + dy, part.w, part.h);
        Self {
            label: moved(self.label),
            name: moved(self.name),
            glyph: moved(self.glyph),
            level: moved(self.level),
            help: moved(self.help),
            technical: moved(self.technical),
            bounds: moved(self.bounds),
            body: moved(self.body),
            note: moved(self.note),
            control: moved(self.control),
            reset: moved(self.reset),
            row: moved(self.row),
        }
    }

    /// The row of a line that acts under this one (an alert), from `top`: from the start of the
    /// name to the end of the control, a control high, so that its button ends under the end of
    /// the control above.
    pub fn alert_row(&self, top: i64) -> Rect {
        Rect::new(
            self.label.x,
            top,
            self.control.right() - self.label.x,
            self.control.h,
        )
    }

    /// The name, its glyph and its tag in the column `label` of a head from `top`, `head` high: the
    /// name after the place of the mark, as wide as its words within the room the glyph and the tag
    /// leave (all the room when the line has neither), the glyph and the tag after it, each in the
    /// middle of the head.
    fn lay_head(
        text: &Text,
        look: &Look,
        (label, top, head): (Rect, i64, i64),
        words: &SettingWords<'_>,
    ) -> (Rect, Rect, Rect) {
        let start = label.x + look.modified_mark + look.label_glyph_gap;
        let room = (label.right() - start).max(0);
        let glyph_room = if words.glyph.is_some() {
            look.label_glyph_gap + look.glyph_small
        } else {
            0
        };
        // Measured once: the room it keeps, then its own rectangle.
        let level_width = words.level.map(|(said, _)| Tag::width(text, look, said));
        let level_room = level_width.map_or(0, |width| look.gap + width);
        let name_width = if glyph_room + level_room == 0 {
            room
        } else {
            text.width(look.setting_style, words.name)
                .min(room - glyph_room - level_room)
                .max(0)
        };
        let name = Rect::new(start, label.y, name_width, label.h);
        // The glyph whole in the column, or not placed: never drawn over the control.
        let side = look.glyph_small;
        let glyph_x = name.right() + look.label_glyph_gap;
        let glyph = if words.glyph.is_some() && glyph_x + side <= label.right() {
            Rect::new(glyph_x, centred_in(top, head, side), side, side)
        } else {
            Rect::new(name.right(), label.y, 0, 0)
        };
        let level = match level_width {
            Some(width) => {
                let x = glyph.right() + look.gap;
                let height = Tag::height(text, look);
                let width = width.min(label.right() - x).max(0);
                Rect::new(x, centred_in(top, head, height), width, height)
            }
            None => Rect::new(glyph.right(), label.y, 0, 0),
        };
        (name, glyph, level)
    }

    /// Draws `words` in the parts of the line (laid with the same words): the mark if `modified`
    /// and the name, its glyph muted, its tag, the words that explain, the technical name, the bounds;
    /// and its rule. The control, the button of the default and the line that acts of the note (an
    /// [`ActionLine`] the caller keeps with its button, at [`Self::note`]) are the caller's.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        words: &SettingWords<'_>,
        modified: bool,
    ) {
        if modified {
            let at = (self.label.x, self.label.middle().1);
            super::name::draw_mark(canvas, look, at, look.accent);
        }
        Words::write_at(
            canvas,
            text,
            (self.name.x, self.name.y),
            (look.setting_style, look.text),
            words.name,
            (self.name.w, Cut::End),
        );
        if let Some(icon) = words.glyph
            && self.glyph.w > 0
        {
            let at = (self.glyph.x, self.glyph.y);
            Glyph::put(canvas, text, icon, (at, self.glyph.w), look.muted);
        }
        if let Some(level) = words.level {
            Tag::draw(canvas, (text, look), self.level, level);
        }
        let (ink, style) = look.caption;
        if !words.help.is_empty() {
            Words::write_at(
                canvas,
                text,
                (self.help.x, self.help.y),
                (style, ink),
                words.help,
                (self.help.w, Cut::End),
            );
        }
        if !words.technical.is_empty() {
            Words::write_at(
                canvas,
                text,
                (self.technical.x, self.technical.y),
                (TECHNICAL_NAME, ink),
                words.technical,
                (self.technical.w, Cut::End),
            );
        }
        if !words.bounds.is_empty() {
            Words::write_at(
                canvas,
                text,
                (self.bounds.x, self.bounds.y),
                (TECHNICAL_NAME, ink),
                words.bounds,
                (self.bounds.w, Cut::End),
            );
        }
        canvas.fill(
            self.row.x,
            self.row.bottom() - look.edge,
            self.row.w,
            look.edge,
            look.elevated,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{canvas, changed_box, look_and_text};
    use super::super::{ActionLine, ActionWords, Button, Look, Rect, Tag};
    use super::{SettingLine, SettingWords, TECHNICAL_NAME};
    use crate::canvas::Canvas;
    use crate::icons::Icon;
    use crate::text::Text;

    /// Fixed (test): the width of the lines laid, in pixels.
    const WIDTH: i64 = 720;

    /// Whether the middles down of `one` and `other` are within a pixel of each other.
    fn level_with(one: Rect, other: Rect) -> bool {
        (one.middle_px().1 - other.middle_px().1).abs() <= 1
    }

    /// The canvas of `height` pixels the line showing `words` is drawn on, and its note, if any.
    fn drawn(
        sides: (&Text, &Look),
        (line, height): (&SettingLine, i64),
        words: &SettingWords<'_>,
    ) -> Canvas {
        let mut sheet = canvas(WIDTH as u32, height as u32);
        line.draw(&mut sheet, sides, words, false);
        if let Some(note) = &words.note {
            ActionLine::default().draw(&mut sheet, sides, line.note, note);
        }
        sheet
    }

    #[test]
    fn a_setting_line_places_its_level_mark_its_technical_name_and_its_glyph() {
        let (look, text) = look_and_text();
        let plain_words = SettingWords {
            name: "Steps of undo",
            help: "How many steps of undo a document keeps.",
            ..SettingWords::default()
        };
        let words = SettingWords {
            technical: "history.max_steps",
            // The lock of a setting only an administrator writes.
            glyph: Some(Icon::Padlock),
            level: Some(("Project", look.accent)),
            ..plain_words
        };
        let line = SettingLine::lay(&text, &look, WIDTH, &words);
        let plain = SettingLine::lay(&text, &look, WIDTH, &plain_words);
        let tall = text.line_height(TECHNICAL_NAME);
        assert_eq!(line.row.h, plain.row.h + tall);
        // Its head is that of a plain line: the column of the name, the control, the default.
        assert_eq!(
            (line.label, line.control, line.reset, line.help),
            (plain.label, plain.control, plain.reset, plain.help)
        );
        // The name as wide as its words, its glyph after it, its tag after them, in its column,
        // each in the middle of the head.
        assert_eq!(line.name.w, text.width(look.setting_style, words.name));
        assert_eq!(line.glyph.x, line.name.right() + look.label_glyph_gap);
        assert_eq!(line.glyph.w, look.glyph_small);
        assert_eq!(line.level.x, line.glyph.right() + look.gap);
        assert_eq!(line.level.w, Tag::width(&text, &look, "Project"));
        assert!(line.level.right() <= line.label.right(), "{line:?}");
        assert!(level_with(line.glyph, line.control) && level_with(line.level, line.control));
        // Its technical name in small right under the words that explain, from their start.
        assert_eq!(
            line.technical,
            Rect::new(line.help.x, line.help.bottom(), line.help.w, tall)
        );
        assert!(line.technical.bottom() + look.setting_padding <= line.row.bottom());
        // Placed elsewhere, its parts move with it, nothing laid again.
        let moved = line.at((30, 400));
        assert_eq!(
            (
                moved.level.x - line.level.x,
                moved.technical.y - line.technical.y
            ),
            (30, 400)
        );
        assert_eq!(moved.row.h, line.row.h);

        // A long name gives way to its glyph and its tag, which stay whole in the column.
        let long = SettingWords {
            name: "The most steps of undo a document keeps before it forgets the first",
            ..words
        };
        let cut = SettingLine::lay(&text, &look, WIDTH, &long);
        assert_eq!(cut.level.w, line.level.w);
        assert!(cut.level.right() <= cut.label.right(), "{cut:?}");
        assert!(cut.name.w < text.width(look.setting_style, long.name));
        // A line too narrow for its glyph does not place it; a line without words that explain
        // keeps no height for them.
        let narrow = SettingLine::lay(&text, &look, look.modified_mark * 2, &words);
        assert_eq!(narrow.glyph.w, 0, "{narrow:?}");
        let unexplained = SettingWords { help: "", ..words };
        assert_eq!(
            SettingLine::lay(&text, &look, WIDTH, &unexplained).help.h,
            0
        );

        // Drawn, the line writes each part where it lies: what the glyph, the tag and the
        // technical name add is in their rectangles.
        // The plain line as tall, so that their rules lie at one place.
        let plain = SettingLine {
            row: line.row,
            ..plain
        };
        let height = line.row.h;
        let alone = drawn((&text, &look), (&plain, height), &plain_words);
        let shown = drawn((&text, &look), (&line, height), &words);
        let parts = [line.glyph, line.level, line.technical];
        let changed = changed_box(&alone, &shown);
        assert!(
            changed.is_some_and(|changed| changed
                .within(&line.glyph.bounding(&line.level).bounding(&line.technical))),
            "{changed:?} out of {parts:?}"
        );
        for part in parts {
            // Each part, the others blanked, draws in its own rectangle only.
            let only = |mut sheet: Canvas| {
                for other in parts.iter().filter(|other| **other != part) {
                    sheet.fill(other.x, other.y, other.w, other.h, [0; 4]);
                }
                sheet
            };
            let changed = changed_box(
                &only(drawn((&text, &look), (&plain, height), &plain_words)),
                &only(drawn((&text, &look), (&line, height), &words)),
            );
            assert!(
                changed.is_some_and(|changed| changed.within(&part)),
                "{changed:?} out of {part:?}"
            );
        }

        // Drawn again, nothing is allocated.
        let mut sheet = drawn((&text, &look), (&line, height), &words);
        let counted = allocation_counter::measure(|| {
            line.draw(&mut sheet, (&text, &look), &words, true);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    #[test]
    fn a_setting_line_places_its_note_and_its_button_under_its_help() {
        let (look, text) = look_and_text();
        let plain = SettingWords {
            name: "Language",
            help: "The language of the editor.",
            ..SettingWords::default()
        };
        let sentence = "The windows of the system stay in the language the system gives the \
                        program. To change them, open the settings of the system, then the \
                        languages of the programs, and open the editor again.";
        let note = ActionWords {
            words: sentence,
            action: "Open the settings",
            ink: look.text,
            wrap: true,
        };
        let noted = SettingWords {
            note: Some(note),
            ..plain
        };
        let line = SettingLine::lay(&text, &look, WIDTH, &noted);
        let before = SettingLine::lay(&text, &look, WIDTH, &plain);
        // The button of the end of the line keeps its place and its role.
        assert_eq!((line.reset, line.control), (before.reset, before.control));
        // The note, a line that acts, a gap under the words that explain, from their start to the
        // end of the button of the default; its button at its end, as wide as its words.
        assert_eq!(
            (line.note.x, line.note.y, line.note.right()),
            (
                line.help.x,
                line.help.bottom() + look.gap,
                line.reset.right()
            )
        );
        let (words, button) = ActionLine::parts(&text, &look, line.note, &note);
        let width = Button::width(&text, &look, note.action);
        assert_eq!(
            button,
            Rect::new(line.reset.right() - width, line.note.y, width, look.control)
        );
        assert!(
            button.y >= line.reset.bottom(),
            "under the button of the default"
        );
        assert_eq!(words.right() + look.gap, button.x);
        // Its sentence wrapped on its lines, all in the line.
        assert!(words.h > look.control, "the sentence is wrapped");
        assert_eq!(line.note.h, words.h);
        assert_eq!(line.row.h, line.note.bottom() + look.setting_padding);
        // A note without a button runs to the end of the line.
        let quiet = ActionWords { action: "", ..note };
        let (words, button) = ActionLine::parts(&text, &look, line.note, &quiet);
        assert_eq!((words.right(), button.w), (line.reset.right(), 0));

        // Drawn, its sentence and its button are in its place; drawn again, nothing is
        // allocated.
        let height = line.row.h;
        let before = SettingLine {
            row: line.row,
            ..before
        };
        let changed = changed_box(
            &drawn((&text, &look), (&before, height), &plain),
            &drawn((&text, &look), (&line, height), &noted),
        );
        assert!(
            changed.is_some_and(|changed| changed.within(&line.note)),
            "{changed:?} out of {:?}",
            line.note
        );
        let mut sheet = drawn((&text, &look), (&line, height), &noted);
        let acting = ActionLine::default();
        let counted = allocation_counter::measure(|| {
            line.draw(&mut sheet, (&text, &look), &noted, false);
            acting.draw(&mut sheet, (&text, &look), line.note, &note);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    #[test]
    fn a_note_drawn_or_played_lays_no_word_but_what_it_writes() {
        use super::super::Event;
        use super::super::empty::lines_height;
        use super::super::test_kit::NONE;
        /// Fixed (test): the times the words of the button are laid out in a drawing: measured
        /// for its place, then by the button that writes them.
        const BUTTON_WORDS: usize = 3;
        let (look, text) = look_and_text();
        let note = ActionWords {
            words: "The windows of the system stay in the language the system gives the program. \
                    To change them, open the settings of the system, then open the editor again.",
            action: "Open the settings",
            ink: look.text,
            wrap: true,
        };
        let words = SettingWords {
            name: "Language",
            note: Some(note),
            ..SettingWords::default()
        };
        let row = SettingLine::lay(&text, &look, WIDTH, &words).note;
        let mut sheet = canvas(WIDTH as u32, row.bottom() as u32);
        let mut acting = ActionLine::default();
        // Seen once, so that what follows counts the same texts in the caches.
        acting.draw(&mut sheet, (&text, &look), row, &note);
        let counted = |work: &mut dyn FnMut()| {
            let before = text.laid();
            work();
            text.laid() - before
        };
        // The pointer over it measures the words of its button only, never its sentence.
        let moved = counted(&mut || {
            acting.event(Event::Move((5.0, 5.0), NONE), (&text, &look), row, &note);
        });
        let button_words = counted(&mut || {
            Button::width(&text, &look, note.action);
        });
        assert_eq!(moved, button_words, "the sentence laid out by an event");
        // Drawn, it lays out its sentence once, wrapping it as it writes it, and the words of its
        // button: within the budget of one wrapping, one writing of each of its lines and the
        // words of its button, measured and written. A second wrapping passes it.
        let drawn = counted(&mut || acting.draw(&mut sheet, (&text, &look), row, &note));
        let (_, room) = ActionLine::button_at(&text, &look, row, note.action);
        let style = look.menu_style;
        let wrapped = counted(&mut || {
            lines_height(&text, style, note.words, room);
        });
        let lines =
            usize::try_from(lines_height(&text, style, note.words, room) / text.line_height(style))
                .unwrap_or(0);
        let budget = wrapped + lines + BUTTON_WORDS * button_words;
        assert!(wrapped > lines, "{wrapped} {lines}");
        assert!(
            drawn <= budget,
            "the sentence laid out again to be drawn: {drawn} > {budget}"
        );
    }
}
