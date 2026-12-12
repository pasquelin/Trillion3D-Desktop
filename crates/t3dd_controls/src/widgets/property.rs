//! The line of a property and what goes with it: from its start, the column of its name (muted,
//! 30 % of the line and 200 points at most, a rule at its end, the name cut with an ellipsis, a
//! glyph or the chevron of a fold before it if any), its control, and the column of its actions at
//! its end, with room kept for two buttons of the height of a control so that every control of a
//! panel ends at the same place. The button that puts back the default sits in it, always drawn,
//! played only while the value differs from its default. Under a
//! line, a line of help (muted) or of alert (in the color of danger); at the end of a line, a
//! readout of 56 points with digits of one width. A block of fields groups lines on the surface.

use super::empty::{Align, draw_lines, lines_height};
use super::{ButtonState, Event, Intent, Look, Rect, ToolButton, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{PERMILLE, TWICE};
use crate::text::{Cut, Style, Text};

/// Where the parts of a line of property lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertyLine {
    /// The column of the name, its rule at its end.
    pub label: Rect,
    /// The control.
    pub control: Rect,
    /// The column of the actions at the end.
    pub actions: Rect,
}

impl PropertyLine {
    /// The parts of the line at `row`. The column of the actions reaches past the end of the row
    /// into its margin by the space around a glyph in a control, so that its glyphs end where
    /// every field of the panel ends; on a line too narrow for it, it shrinks rather than lie over
    /// the column of the name.
    pub fn at(look: &Look, row: Rect) -> Self {
        let (share, most) = look.label_share;
        let label = (row.w * share / PERMILLE).min(most);
        let end = row.right() + Self::bleed(look);
        let actions_x = (end - look.line_actions * look.control).max(row.x + label + look.gap);
        let control_x = row.x + label + look.gap;
        Self {
            label: Rect::new(row.x, row.y, label, row.h),
            control: Rect::new(
                control_x,
                row.y,
                (actions_x - look.gap - control_x).max(0),
                row.h,
            ),
            actions: Rect::new(actions_x, row.y, (end - actions_x).max(0), row.h),
        }
    }

    /// The parts of a line whose name stands on `name` and whose control (several lines) lies a
    /// `gap` under it, `height` high and as wide as the name's row: no column of the name, no
    /// column of actions (the web editor's stacked `PropertyRow`).
    pub fn stacked(name: Rect, (gap, height): (i64, i64)) -> Self {
        let control = Rect::new(name.x, name.bottom() + gap, name.w, height);
        Self {
            label: name,
            control,
            actions: Rect::new(control.right(), control.y, 0, height),
        }
    }

    /// How far the column of the actions reaches past the end of a row, in pixels.
    pub fn bleed(look: &Look) -> i64 {
        crate::numbers::centred_in(0, look.control, look.glyph_row)
    }

    /// Whether `name` (with a glyph before it if `icon`) is cut in the column of the name: its
    /// whole name is then for a tooltip.
    pub fn label_cut(&self, text: &Text, look: &Look, name: &str, icon: bool) -> bool {
        let glyph = icon.then_some(look.glyph_row);
        text.width(look.menu_style, name) > self.label_room(look, glyph)
    }

    /// The room of the name in the column of the name, after a glyph of `glyph` pixels if any:
    /// the space of a gap is kept before its rule.
    fn label_room(&self, look: &Look, glyph: Option<i64>) -> i64 {
        let glyph = glyph.map_or(0, |side| side + look.label_glyph_gap);
        (self.label.w - look.edge - look.gap - glyph).max(0)
    }

    /// The rectangle of the button at `slot` of the column of actions (0 the first): a button of
    /// the height of a control, one to a slot.
    pub fn action(&self, look: &Look, slot: i64) -> Rect {
        let side = look.control;
        Rect::new(
            self.actions.x + slot * side,
            self.actions.centred_y(side),
            side,
            side,
        )
    }

    /// Greys the line as what cannot be played (a setting not developed yet): its control and its
    /// end under the grey of `ground`, its name still read.
    pub fn grey(&self, canvas: &mut Canvas, look: &Look, ground: Pixel) {
        let span = Rect::new(
            self.control.x,
            self.control.y,
            self.actions.right() - self.control.x,
            self.control.h,
        );
        paint::grey(canvas, look, span, ground);
    }

    /// The whole line, from its name to the end of its column of actions, down to the bottom of
    /// its control (under its name when it stands above it).
    pub fn whole(&self) -> Rect {
        Rect::new(
            self.label.x,
            self.label.y,
            self.actions.right() - self.label.x,
            self.label.bottom().max(self.control.bottom()) - self.label.y,
        )
    }

    /// The same line moved down by `rows` lines of its height, a gap between two: the line of an
    /// axis under a line unfolded.
    pub fn below(&self, look: &Look, rows: i64) -> Self {
        let down = rows * (self.label.h + look.gap);
        let moved = |rect: Rect| Rect::new(rect.x, rect.y + down, rect.w, rect.h);
        Self {
            label: moved(self.label),
            control: moved(self.control),
            actions: moved(self.actions),
        }
    }

    /// Draws the name of the line: muted, cut with an ellipsis, `icon` before it if any, the rule
    /// at the end of its column.
    pub fn draw_label(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        name: &str,
        icon: Option<Icon>,
    ) {
        self.draw_name(
            canvas,
            (text, look),
            name,
            icon.map(|icon| (icon, look.glyph_row)),
        );
    }

    /// Draws the name of a line that folds (a vector unfolded into a line per axis): the chevron
    /// before it, down when `unfolded`, muted as the name.
    pub fn draw_fold_label(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        name: &str,
        unfolded: bool,
    ) {
        self.draw_name(
            canvas,
            (text, look),
            name,
            Some((Icon::fold(unfolded), look.glyph_small)),
        );
    }

    /// Draws `name` in the column of the name, after `glyph` (an icon and its side) if any, the
    /// rule at the end of the column.
    fn draw_name(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        name: &str,
        glyph: Option<(Icon, i64)>,
    ) {
        let style = look.menu_style;
        let rule_x = self.label.right() - look.edge;
        canvas.fill(rule_x, self.label.y, look.edge, self.label.h, look.border);
        let mut x = self.label.x;
        if let Some((icon, side)) = glyph {
            text.icon(
                canvas,
                icon,
                x,
                self.label.centred_y(side),
                side,
                look.muted,
            );
            x += side + look.label_glyph_gap;
        }
        let room = self.label_room(look, glyph.map(|(_, side)| side));
        let top = text.centred(style, self.label.y, self.label.h);
        text.draw_within(canvas, (x, top), style, look.muted, name, room, Cut::End);
    }
}

/// The columns of a chooser (a list, a file) in a section where a line wears a glyph of its own,
/// within the control of its line: the box of the glyph of what it holds, its control, the room of
/// its tools (a list has none), so that every chooser of the section starts at the same place and
/// none leaves a hole where the others show a glyph. Every other kind of control fills the whole
/// control of its line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChooserColumns {
    /// The box of the glyph.
    pub glyph: Rect,
    /// The control.
    pub control: Rect,
    /// The room of the tools.
    pub tools: Rect,
    /// The tools the room is kept for.
    count: i64,
}

impl ChooserColumns {
    /// The columns of the chooser whose line gives it `span`, the room of all its tools kept; on a
    /// line too narrow, the tools and then the glyph shrink before the control is left nothing.
    pub fn of(look: &Look, span: Rect) -> Self {
        Self::keeping(look, span, look.field_columns.2)
    }

    /// The same columns keeping the room of `count` tools (one, where a narrow section folds them
    /// into « ⋯ »).
    pub fn keeping(look: &Look, span: Rect, count: i64) -> Self {
        let (glyph_side, gap, _, tool) = look.field_columns;
        let glyph_w = glyph_side.min(span.w);
        let glyph = Rect::new(
            span.x,
            crate::numbers::centred_in(span.y, span.h.max(glyph_side), glyph_side),
            glyph_w,
            glyph_side.min(span.h),
        );
        let room = (span.w - glyph_w - TWICE * gap).max(0);
        let tools_w = (count * tool + (count - 1).max(0) * gap).min(room);
        let tools = Rect::new(span.right() - tools_w, span.y, tools_w, span.h);
        let control_x = (glyph.right() + gap).min(tools.x);
        let control = Rect::new(
            control_x,
            span.y,
            (tools.x - gap - control_x).max(0),
            span.h,
        );
        Self {
            glyph,
            control,
            tools,
            count,
        }
    }

    /// The same columns for a chooser with no tools (a list): its control reaches the end of the
    /// room of the tools, where every other control of the lines ends; only the box of the glyph
    /// stays, so that it starts where the others do.
    pub fn without_tools(self) -> Self {
        let end = self.tools.right();
        Self {
            control: Rect::new(
                self.control.x,
                self.control.y,
                (end - self.control.x).max(0),
                self.control.h,
            ),
            tools: Rect::new(end, self.tools.y, 0, self.tools.h),
            count: 0,
            ..self
        }
    }

    /// The slot of the tool `index` (0 the first) in the room of the tools: a control square each,
    /// the last ending with the room.
    pub fn tool(&self, look: &Look, index: i64) -> Rect {
        let (_, gap, _, side) = look.field_columns;
        let count = self.count;
        let x = self.tools.right() - (count - index) * side - (count - 1 - index) * gap;
        Rect::new(x, self.tools.centred_y(side), side, side)
    }

    /// Draws `icon` in the box of the glyph in `ink`.
    pub fn draw_glyph(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        icon: Icon,
        ink: Pixel,
    ) {
        let side = look.glyph_row.min(self.glyph.w);
        text.icon(
            canvas,
            icon,
            self.glyph.centred_x(side),
            self.glyph.centred_y(side),
            side,
            ink,
        );
    }
}

/// The button that puts back the default value of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResetButton {
    /// Its press.
    state: ButtonState,
}

impl ResetButton {
    /// Takes `event` for the button at `rect`; gives [`Intent::Pressed`] when it is pressed and
    /// the value differs from its default (`differs`).
    pub fn event(&mut self, event: Event<'_>, rect: Rect, differs: bool) -> Intent {
        self.state.disabled = !differs;
        self.state.event(event, rect)
    }

    /// Whether it shows as under the pointer.
    pub fn lit(&self) -> bool {
        self.state.lit()
    }

    /// Draws the button filling `rect`, played only while `differs` (faded otherwise, as a line of
    /// property shows it), its glyph from the cache of icons of `text`.
    pub fn draw_kept(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        differs: bool,
    ) {
        let mut state = self.state;
        state.disabled = !differs;
        let (x, y, glyph, ink) = ToolButton::ground_in(
            canvas,
            look,
            (rect, look.glyph_row),
            &state,
            (false, false, None),
        );
        text.icon(canvas, Icon::Reset, x, y, glyph, ink);
    }

    /// Draws the button filling `rect` as a line of a window of settings shows it: its glyph only
    /// while `differs`; at the default its place stays, empty, not allowed under the pointer.
    pub fn draw_in_window(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        differs: bool,
    ) {
        if differs {
            self.draw_kept(canvas, (text, look), rect, differs);
        }
    }
}

/// Draws the name over a field of a form from `at` within `width`: muted, in the words of the
/// form, one line cut with an ellipsis.
pub fn draw_field_name(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (at, width): ((i64, i64), i64),
    words: &str,
) {
    text.draw_within(
        canvas,
        at,
        look.form_style,
        look.muted,
        words,
        width,
        Cut::End,
    );
}

/// Draws a line of help under a line of property, from `at` within `width`: muted.
pub fn draw_help(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    at: (i64, i64),
    width: i64,
    words: &str,
) {
    draw_under(canvas, text, look, (at, width), (words, look.muted));
}

/// Draws a line under a line of property, from `at` within `width`, in `color`: one line,
/// cut with an ellipsis.
fn draw_under(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    (at, width): ((i64, i64), i64),
    (words, color): (&str, Pixel),
) {
    text.draw_within(canvas, at, look.menu_style, color, words, width, Cut::End);
}

/// Draws the legend of a page of a window from `x`, `y` within `width` (and no wider than the
/// look allows): muted, wrapped on as many lines as it needs; gives the top under it.
pub fn draw_legend(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    ((x, y), width): ((i64, i64), i64),
    words: &str,
) -> i64 {
    let width = width.min(look.legend_width);
    draw_lines(
        canvas,
        text,
        ((x, y), width),
        (Style::Row, look.muted, Align::Start),
        words,
    )
}

/// The height of the legend `words` within `width`, as [`draw_legend`] draws it.
pub fn legend_height(text: &Text, look: &Look, width: i64, words: &str) -> i64 {
    lines_height(text, Style::Row, words, width.min(look.legend_width))
}

/// Draws the sentence a section says of itself from `at` within `width`, under its head and over
/// its lines: muted, wrapped on as many lines as it needs, as the web editor's description of a
/// section; gives the top under it.
pub fn draw_about(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (at, width): ((i64, i64), i64),
    words: &str,
) -> i64 {
    draw_lines(
        canvas,
        text,
        (at, width),
        (Style::Label, look.muted, Align::Start),
        words,
    )
}

/// The height of the sentence `words` of a section within `width`, as [`draw_about`] draws it.
pub fn about_height(text: &Text, width: i64, words: &str) -> i64 {
    lines_height(text, Style::Label, words, width)
}

/// Draws a line of alert under a line of property, from `at` within `width`: in the color of
/// danger.
pub fn draw_alert(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    at: (i64, i64),
    width: i64,
    words: &str,
) {
    draw_under(canvas, text, look, (at, width), (words, look.danger));
}

/// What a line that acts says ([`ActionLine`]): its words, the words of its button (no button when
/// empty), the ink of its words, and whether they wrap on as many lines as they need or are cut
/// with an ellipsis on one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionWords<'a> {
    /// What the line says.
    pub words: &'a str,
    /// The words of its button; none when empty.
    pub action: &'a str,
    /// The ink of its words: the danger's for an alert, the text's for a note.
    pub ink: Pixel,
    /// Whether its words wrap on their lines (a note) or are cut on one (an alert).
    pub wrap: bool,
}

/// A line that acts on what it says: its words from the start of its row, the first line of them
/// in the middle of the height of a control, wrapped or cut with an ellipsis before its button; the
/// button, as wide as its words and a control high, ends with the row. An alert under a setting (a
/// combination another command holds, and the button that takes it all the same) and the note of a
/// line of setting (a sentence of a state, and the button that acts on it) are both one. It holds
/// the press of its button and takes its events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionLine {
    /// The press of its button.
    button: ButtonState,
}

impl ActionLine {
    /// The words and the button of the line at `row` saying `line`: the room of its words (from
    /// the top of the row, as high as they run), the button at its end (empty at the end of the
    /// row when it has none). For laying only: it measures the words, wrapped; drawing, events and
    /// whoever needs only the button take [`Self::button_at`].
    pub fn parts(text: &Text, look: &Look, row: Rect, line: &ActionWords<'_>) -> (Rect, Rect) {
        let (button, width) = Self::button_at(text, look, row, line.action);
        let height = Self::words_height(text, look, width, line);
        (Rect::new(row.x, row.y, width, height), button)
    }

    /// The button of `action` at the end of `row`, as wide as its words (empty at the end of the
    /// row when there is none), and the width of the words of the line, from the start of `row` to
    /// a gap before it (never less than nothing): no word of the line measured, only the words of
    /// the button, as the button draws them.
    pub fn button_at(text: &Text, look: &Look, row: Rect, action: &str) -> (Rect, i64) {
        let (button, end) = if action.is_empty() {
            (Rect::new(row.right(), row.y, 0, 0), row.right())
        } else {
            let width = super::Button::width(text, look, action).min(row.w);
            let button = Rect::new(row.right() - width, row.y, width, look.control);
            (button, button.x - look.gap)
        };
        (button, (end - row.x).max(0))
    }

    /// The height of the line `width` pixels wide saying `line`: a control, or its words when they
    /// run lower.
    pub fn height(text: &Text, look: &Look, width: i64, line: &ActionWords<'_>) -> i64 {
        let row = Rect::new(0, 0, width, look.control);
        Self::parts(text, look, row, line).0.h.max(look.control)
    }

    /// How low the words of `line` run in `width` from the top of the line: their first line in
    /// the middle of a control, the others under it.
    fn words_height(text: &Text, look: &Look, width: i64, line: &ActionWords<'_>) -> i64 {
        let style = look.menu_style;
        let lines = if line.wrap {
            lines_height(text, style, line.words, width)
        } else {
            text.line_height(style)
        };
        text.centred(style, 0, look.control) + lines
    }

    /// Takes `event` for the line at `row` saying `line`: [`Intent::Pressed`] when its button is
    /// pressed; nothing when it has none.
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        row: Rect,
        line: &ActionWords<'_>,
    ) -> Intent {
        if line.action.is_empty() {
            return Intent::None;
        }
        let (button, _) = Self::button_at(text, look, row, line.action);
        self.button.event(event, button)
    }

    /// Draws the line at `row` saying `line`: its words in their ink, wrapped or cut from the start
    /// of the row to a gap before the button, and its button if it has one. Nothing is laid but
    /// what is drawn: the words are wrapped once, as they are written.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        row: Rect,
        line: &ActionWords<'_>,
    ) {
        let (button, width) = Self::button_at(text, look, row, line.action);
        let style = look.menu_style;
        let top = text.centred(style, row.y, look.control);
        if line.wrap {
            draw_lines(
                canvas,
                text,
                ((row.x, top), width),
                (style, line.ink, Align::Start),
                line.words,
            );
        } else {
            draw_under(
                canvas,
                text,
                look,
                ((row.x, top), width),
                (line.words, line.ink),
            );
        }
        if !line.action.is_empty() {
            super::Button::draw(
                canvas,
                text,
                look,
                button,
                (line.action, super::ButtonKind::Neutral),
                &self.button,
            );
        }
    }
}

/// Draws a readout ending at `right` in the middle of `row`: muted, digits of one width, within the
/// width of a readout and the room `row` leaves before `right`.
pub fn draw_readout(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    row: Rect,
    right: i64,
    value: &str,
) {
    let room = look.readout_width.min(right - row.x).max(0);
    draw_figures(canvas, (text, look), row, (right, room), value);
}

/// Draws `value` ending at `right` in the middle of `row`, within `room`: muted, digits of one
/// width, cut at its end. What a readout draws, for a caller that lays the room of its value
/// itself (the readout of a slider, as wide as its widest value).
pub(super) fn draw_figures(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    row: Rect,
    (right, room): (i64, i64),
    value: &str,
) {
    let style = Style::Figures;
    let fitted = text.fit_cut(style, value, room, Cut::End);
    let top = text.centred(style, row.y, row.h);
    text.draw_fitted(
        canvas,
        (right - fitted.width(), top),
        style,
        look.muted,
        fitted,
    );
}

/// Draws a block of fields at `rect`: the surface, its edge and middle corners; nested in another
/// block, the panel.
pub fn draw_block(canvas: &mut Canvas, look: &Look, rect: Rect, nested: bool) {
    let fill = if nested { look.panel } else { look.surface };
    paint::rounded(
        canvas,
        rect,
        look.radius_middle,
        Some(fill),
        Some((look.border, look.edge)),
    );
}
