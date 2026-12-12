//! The line of a setting in a window of settings: on its head its name (after the place of a mark
//! of a change not yet applied, kept whether drawn or not), after the name a glyph (the lock of a
//! setting only an administrator writes) and the tag of the level its value comes from
//! ([`super::Tag`]), its control, and the button that puts back the default at the end (a
//! [`super::ResetButton`] at [`SettingLine::reset`], drawn by [`super::ResetButton::draw_in_window`]:
//! nothing while the value is its default); the words that explain it a gap under the head, across
//! the line; its technical name in small right under them, the one a terminal types; its note a gap
//! under them, across the line, the button of the note at its end, under the button of the end of
//! the line (a [`super::Button`] at [`SettingLine::note_button`], placed by the caller with its
//! state); a rule of the raised surface under the line, a space of 12 points above and under it.
//! The line lays and writes all its words: the window that places it never does.

use super::empty::{Align, draw_lines, lines_height};
use super::{Button, Glyph, Look, Rect, Tag, Words};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{PERMILLE, centred_in};
use crate::text::{Cut, Style, Text};

/// Fixed (chart): the words of the technical name of a setting, in small under the words that
/// explain it: 10 points, monospace, as a readout (a name of code, as the web editor writes one).
const TECHNICAL_NAME: Style = Style::Readout;

/// What a line of setting writes besides its control: given at each laying and each drawing, kept
/// by the caller with its line (the words of the language of the interface, the state of the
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
    /// The glyph after the name, muted: the lock of a setting only an administrator writes.
    pub glyph: Option<Icon>,
    /// The tag after the name and its glyph: the level the value comes from, and the ink of its
    /// words.
    pub level: Option<(&'a str, Pixel)>,
    /// The note of the line: a sentence of a state, and the words of its button (no button when
    /// empty).
    pub note: Option<(&'a str, &'a str)>,
}

/// Where the parts of a line of setting lie. A part the line does not show is empty (no width or
/// no height), where it would start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingLine {
    /// The column of the name: the place of the mark, the name, its glyph and its tag.
    pub label: Rect,
    /// The name, after the place of the mark, no wider than the room its glyph and its tag leave.
    pub name: Rect,
    /// The glyph after the name.
    pub glyph: Rect,
    /// The tag of the level, after the name and its glyph.
    pub level: Rect,
    /// The words that explain, under the name (as wide as the room before the control).
    pub help: Rect,
    /// The technical name, right under the words that explain.
    pub technical: Rect,
    /// The sentence of the note, wrapped on its lines, across the line up to its button.
    pub note: Rect,
    /// The button of the note, at the end of the note, ending under the button of the default.
    pub note_button: Rect,
    /// The control.
    pub control: Rect,
    /// The button that puts back the default.
    pub reset: Rect,
    /// The whole line, its rule at its bottom.
    pub row: Rect,
}

impl SettingLine {
    /// The height of a line with only a name and words that explain or not: the head of a control
    /// high, and the words a gap under it.
    pub fn height(text: &Text, look: &Look, explained: bool) -> i64 {
        Self::lay(
            text,
            look,
            Rect::default(),
            (&SettingWords::default(), explained),
        )
        .1
    }

    /// The height of a line `width` pixels wide showing `words`: the head of a control high, the
    /// words that explain a gap under it, the technical name under them, the note a gap under
    /// them, wrapped within the width of the line.
    pub fn height_with(text: &Text, look: &Look, width: i64, words: &SettingWords<'_>) -> i64 {
        let row = Rect::new(0, 0, width, 0);
        Self::lay(text, look, row, (words, !words.help.is_empty())).1
    }

    /// The parts of the line at `row` with only a name and words that explain: on its head the name
    /// in the middle of the height of a control, the control, the button of the default at the end;
    /// under it, a gap below, the words that explain, across the line (no wider than a legend).
    pub fn at(text: &Text, look: &Look, row: Rect) -> Self {
        Self::lay(text, look, row, (&SettingWords::default(), true)).0
    }

    /// The parts of the line at `row` showing `words`: those of [`Self::at`], the name no wider
    /// than the room its glyph and its tag leave after it in its column, the glyph and the tag in
    /// the middle of the head; the technical name under the words that explain; the note a gap
    /// under them, its button ending under the button of the default.
    pub fn at_with(text: &Text, look: &Look, row: Rect, words: &SettingWords<'_>) -> Self {
        Self::lay(text, look, row, (words, !words.help.is_empty())).0
    }

    /// The parts of the line at `row` showing `words`, the words that explain counted or not
    /// (`explained`), and the height of the line: the one laying of a line of setting.
    fn lay(
        text: &Text,
        look: &Look,
        row: Rect,
        (words, explained): (&SettingWords<'_>, bool),
    ) -> (Self, i64) {
        let inner = row.inset_y(look.setting_padding);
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
        let help = Rect::new(inner.x, first, across, text.line_height(look.caption.1));
        let mut bottom = if explained {
            help.bottom()
        } else {
            inner.y + head
        };
        let technical = if words.technical.is_empty() {
            Rect::new(inner.x, bottom, across, 0)
        } else {
            let top = if explained { bottom } else { first };
            let technical = Rect::new(inner.x, top, across, text.line_height(TECHNICAL_NAME));
            bottom = technical.bottom();
            technical
        };
        let (note, note_button) = match words.note {
            Some((sentence, action)) => {
                let top = bottom + look.gap;
                let (note, button) = Self::lay_note(
                    text,
                    look,
                    (inner.x, top, reset.right()),
                    (sentence, action),
                );
                bottom = note.bottom().max(button.bottom());
                (note, button)
            }
            None => (
                Rect::new(inner.x, bottom, 0, 0),
                Rect::new(reset.right(), bottom, 0, 0),
            ),
        };
        let line = Self {
            label,
            name,
            glyph,
            level,
            help,
            technical,
            note,
            note_button,
            control: Rect::new(
                control_x,
                centred_in(inner.y, head, look.control),
                (reset.x - look.gap - control_x).max(0),
                look.control,
            ),
            reset,
            row,
        };
        (line, bottom - row.y + look.setting_padding)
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
        let glyph = if words.glyph.is_some() {
            let side = look.glyph_small;
            let x = name.right() + look.label_glyph_gap;
            Rect::new(x, centred_in(top, head, side), side, side)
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

    /// The note from `x`, `top` up to `end` (the end of the button of the default): its button, as
    /// wide as the words `action`, ending at `end`, a control high (none when `action` is empty);
    /// its `sentence` wrapped from `x` to a gap before the button, its first line in the middle of
    /// the button.
    fn lay_note(
        text: &Text,
        look: &Look,
        (x, top, end): (i64, i64, i64),
        (sentence, action): (&str, &str),
    ) -> (Rect, Rect) {
        let style = look.caption.1;
        if action.is_empty() {
            let width = (end - x).max(0);
            let height = lines_height(text, style, sentence, width);
            return (Rect::new(x, top, width, height), Rect::new(end, top, 0, 0));
        }
        let wide = Button::width(text, look, action).min((end - x).max(0));
        let button = Rect::new(end - wide, top, wide, look.control);
        let width = (button.x - look.gap - x).max(0);
        let words_top = centred_in(top, look.control, text.line_height(style));
        let height = lines_height(text, style, sentence, width);
        (Rect::new(x, words_top, width, height), button)
    }

    /// The row of a line of alert ([`super::AlertLine`]) at `rect`, under a line of setting: from
    /// the start of the name to the end of the control, a control high from the top of `rect`, so
    /// that its button ends under the end of the control above.
    pub fn alert_row(text: &Text, look: &Look, rect: Rect) -> Rect {
        let line = Self::at(
            text,
            look,
            Rect::new(
                rect.x,
                rect.y - look.setting_padding,
                rect.w,
                rect.h + look.setting_padding,
            ),
        );
        Rect::new(
            line.label.x,
            line.control.y,
            line.control.right() - line.label.x,
            line.control.h,
        )
    }

    /// Draws the name of the line after the place of its mark (the mark drawn there if
    /// `modified`: the name never moves), the words that explain if any, and its rule.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (name, help): (&str, &str),
        modified: bool,
    ) {
        let words = SettingWords {
            name,
            help,
            ..SettingWords::default()
        };
        self.draw_with(canvas, (text, look), &words, modified);
    }

    /// Draws `words` in the parts of the line (laid by [`Self::at_with`] with the same words): the
    /// mark if `modified` and the name, its glyph muted, its tag, the words that explain, the
    /// technical name, the sentence of the note in the color of text; and its rule. The control,
    /// the button of the default and the button of the note are the caller's, at their parts.
    pub fn draw_with(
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
        text.draw_within(
            canvas,
            (self.name.x, self.name.y),
            look.setting_style,
            look.text,
            words.name,
            self.name.w,
            Cut::End,
        );
        if let Some(icon) = words.glyph {
            let at = (self.glyph.x, self.glyph.y);
            Glyph::put(canvas, text, icon, (at, self.glyph.w), look.muted);
        }
        if let Some(level) = words.level {
            Tag::draw(canvas, (text, look), self.level, level);
        }
        let (ink, style) = look.caption;
        if !words.help.is_empty() {
            text.draw_within(
                canvas,
                (self.help.x, self.help.y),
                style,
                ink,
                words.help,
                self.help.w,
                Cut::End,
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
        if let Some((sentence, _)) = words.note {
            draw_lines(
                canvas,
                text,
                ((self.note.x, self.note.y), self.note.w),
                (style, look.text, Align::Start),
                sentence,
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
    use super::super::Look;
    use super::super::empty::lines_height;
    use super::super::test_kit::{canvas, changed_box, look, text};
    use super::super::{Button, Rect, Tag};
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

    /// The canvas of the line showing `words`, laid at its height.
    fn drawn(sides: (&Text, &Look), line: &SettingLine, words: &SettingWords<'_>) -> Canvas {
        let mut sheet = canvas(WIDTH as u32, line.row.h as u32);
        line.draw_with(&mut sheet, sides, words, false);
        sheet
    }

    /// The smallest rectangle that holds all of `parts`.
    fn around(parts: &[Rect]) -> Rect {
        let left = parts.iter().map(|part| part.x).min().unwrap_or(0);
        let top = parts.iter().map(|part| part.y).min().unwrap_or(0);
        let right = parts.iter().map(|part| part.right()).max().unwrap_or(0);
        let bottom = parts.iter().map(|part| part.bottom()).max().unwrap_or(0);
        Rect::new(left, top, right - left, bottom - top)
    }

    #[test]
    fn a_setting_line_places_its_level_mark_its_technical_name_and_its_glyph() {
        let (look, text) = (look(1.0), text(1.0));
        let plain_words = SettingWords {
            name: "Steps of undo",
            help: "How many steps of undo a document keeps.",
            ..SettingWords::default()
        };
        let words = SettingWords {
            technical: "history.max_steps",
            glyph: Some(Icon::Eye),
            level: Some(("Project", look.accent)),
            ..plain_words
        };
        let height = SettingLine::height_with(&text, &look, WIDTH, &words);
        let tall = text.line_height(TECHNICAL_NAME);
        assert_eq!(height, SettingLine::height(&text, &look, true) + tall);
        let row = Rect::new(0, 0, WIDTH, height);
        let line = SettingLine::at_with(&text, &look, row, &words);
        let plain = SettingLine::at(&text, &look, row);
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
        assert!(line.technical.bottom() + look.setting_padding <= row.bottom());

        // A long name gives way to its glyph and its tag, which stay whole in the column.
        let long = SettingWords {
            name: "The most steps of undo a document keeps before it forgets the first",
            ..words
        };
        let cut = SettingLine::at_with(&text, &look, row, &long);
        assert_eq!(cut.level.w, line.level.w);
        assert!(cut.level.right() <= cut.label.right(), "{cut:?}");
        assert!(cut.name.w < text.width(look.setting_style, long.name));

        // Drawn, the line writes each part where it lies: what the glyph, the tag and the
        // technical name add is in their rectangles.
        let before = SettingLine::at_with(&text, &look, row, &plain_words);
        let alone = drawn((&text, &look), &before, &plain_words);
        let shown = drawn((&text, &look), &line, &words);
        let parts = [line.glyph, line.level, line.technical];
        let changed = changed_box(&alone, &shown);
        assert!(
            changed.is_some_and(|changed| changed.within(&around(&parts))),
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
                &only(drawn((&text, &look), &before, &plain_words)),
                &only(drawn((&text, &look), &line, &words)),
            );
            assert!(
                changed.is_some_and(|changed| changed.within(&part)),
                "{changed:?} out of {part:?}"
            );
        }

        // Drawn again, nothing is allocated.
        let mut sheet = drawn((&text, &look), &line, &words);
        let counted = allocation_counter::measure(|| {
            line.draw_with(&mut sheet, (&text, &look), &words, true);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    #[test]
    fn a_setting_line_places_its_note_and_its_button_under_its_help() {
        let (look, text) = (look(1.0), text(1.0));
        let plain = SettingWords {
            name: "Language",
            help: "The language of the editor.",
            ..SettingWords::default()
        };
        let sentence = "The windows of the system stay in the language the system gives the \
                        program. To change them, open the settings of the system, then the \
                        languages of the programs, and open the editor again.";
        let noted = SettingWords {
            note: Some((sentence, "Open the settings")),
            ..plain
        };
        // Without a note, the line is the one of before.
        assert_eq!(
            SettingLine::height_with(&text, &look, WIDTH, &plain),
            SettingLine::height(&text, &look, true)
        );
        let height = SettingLine::height_with(&text, &look, WIDTH, &noted);
        let row = Rect::new(0, 0, WIDTH, height);
        let line = SettingLine::at_with(&text, &look, row, &noted);
        let before = SettingLine::at_with(&text, &look, row, &plain);
        // The button of the end of the line keeps its place and its role.
        assert_eq!((line.reset, line.control), (before.reset, before.control));
        // The note a gap under the words that explain, from their start; its button at its end,
        // as wide as its words, ending under the button of the default.
        let width = Button::width(&text, &look, "Open the settings");
        assert_eq!(
            line.note_button,
            Rect::new(
                line.reset.right() - width,
                line.help.bottom() + look.gap,
                width,
                look.control
            )
        );
        assert!(line.note_button.y >= line.reset.bottom());
        assert_eq!(line.note.x, line.help.x);
        assert_eq!(line.note.right() + look.gap, line.note_button.x);
        // Its sentence wrapped on its lines, all in the line.
        let caption = text.line_height(look.caption.1);
        assert_eq!(
            line.note.h,
            lines_height(&text, look.caption.1, sentence, line.note.w)
        );
        assert!(line.note.h > caption, "the sentence is wrapped");
        assert_eq!(
            height,
            line.note.bottom().max(line.note_button.bottom()) + look.setting_padding
        );
        // A note without a button runs to the end of the line.
        let quiet = SettingWords {
            note: Some((sentence, "")),
            ..plain
        };
        let alone = SettingLine::at_with(&text, &look, row, &quiet);
        assert_eq!(
            (alone.note.right(), alone.note_button.w),
            (alone.reset.right(), 0)
        );

        // Drawn, its sentence is in its place; drawn again, nothing is allocated.
        let changed = changed_box(
            &drawn((&text, &look), &before, &plain),
            &drawn((&text, &look), &line, &noted),
        );
        assert!(
            changed.is_some_and(|changed| changed.within(&line.note)),
            "{changed:?} out of {:?}",
            line.note
        );
        let mut sheet = drawn((&text, &look), &line, &noted);
        let counted = allocation_counter::measure(|| {
            line.draw_with(&mut sheet, (&text, &look), &noted, false);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}
