//! Buttons: a button of text (neutral on the surface, or the main one in the accent), and the
//! square button of a glyph of a bar of tools, of the header of a panel or of a row of a list.
//! A press and a release on it press it (Enter or Space too, when the caller gives it the keys).
//! A button that cannot be played is at 40 % and keeps its background under the pointer.

use super::pointer::Pointer;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::TWICE;
use crate::text::{Cut, Text};

/// The kind of a button of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// On the surface: the default.
    Neutral,
    /// In the accent: the main action of a form.
    Primary,
    /// In the accent, its words semibold, its corners small, edged in the accent, a step darker
    /// under the pointer: the button that makes a project, at the head of a column.
    Project,
}

/// Where a button of a glyph sits: it sets its size and the size of its glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolHost {
    /// A bar of tools: the height of a control, a glyph of 16.
    Bar,
    /// The header of a panel: the height of a control, a glyph of 14.
    Header,
    /// A row of a list: smaller, a glyph of 14.
    Row,
    /// A rail of panels, and what lines up with it (the full screen at the end of the head of the
    /// window): 36 points, a glyph of 22.
    Rail,
    /// A tab of a document, the button that closes it: 16 points, a glyph of 12.
    Tab,
}

/// Fixed (standard): the keys that press a button when the caller gives it the keys.
pub(super) const PRESSING_KEYS: &[Key] = &[Key::Enter, Key::Space];

/// The state of a control that is pressed, kept by the caller: a button, and the state a switch
/// ([`super::Toggle`]) and a box to check ([`super::Checkbox`]) hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonState {
    /// The pointer over it.
    pointer: Pointer,
    /// Whether it cannot be played.
    disabled: bool,
}

impl ButtonState {
    /// Whether it cannot be played.
    #[inline]
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Makes it playable or not: the one way to grey a control that is pressed. Greyed, it lets
    /// go of the press it held: the release that follows plays nothing, even once it can be
    /// played again.
    #[inline]
    pub fn set_disabled(&mut self, disabled: bool) {
        if disabled {
            self.pointer.let_go();
        }
        self.disabled = disabled;
    }

    /// A button at rest, playable.
    pub const AT_REST: Self = Self {
        pointer: Pointer::AT_REST,
        disabled: false,
    };

    /// A button that cannot be played, the pointer elsewhere: one drawn again at each painting, what
    /// it plays not made yet or refused.
    pub const GREYED: Self = Self {
        pointer: Pointer::AT_REST,
        disabled: true,
    };

    /// A button playable, under the pointer if `over`: one drawn again at each painting of a
    /// layer that knows where the pointer is, and takes its clicks itself.
    pub const fn hovering(over: bool) -> Self {
        Self {
            pointer: Pointer::hovering(over),
            disabled: false,
        }
    }

    /// Takes `event` for the button at `rect`; gives [`Intent::Pressed`] when it is pressed.
    pub fn event(&mut self, event: Event<'_>, rect: Rect) -> Intent {
        if self.played(event, rect, PRESSING_KEYS) {
            Intent::Pressed
        } else {
            Intent::None
        }
    }

    /// Takes `event` for the control at `rect`: whether it is played, by a click on it (the
    /// main button down on it, then up on it) or by one of `keys`, and can be played. A control
    /// that cannot be played takes no press, and greying it lets go of the one it held (it never
    /// shows pressed, and a release on it plays nothing once it can be played again); the
    /// pointer over it is followed all the same: its tooltip still says why.
    pub(super) fn played(&mut self, event: Event<'_>, rect: Rect, keys: &[Key]) -> bool {
        let played = match event {
            Event::Key(key, _) => keys.contains(&key),
            Event::Down(..) if self.disabled => false,
            _ => self.pointer.click(event, rect),
        };
        played && !self.disabled
    }

    /// Whether it shows as under the pointer (never when it cannot be played).
    pub fn lit(&self) -> bool {
        self.pointer.hover() && !self.disabled
    }

    /// Whether the main button went down on it and is not up yet.
    pub fn pressed(&self) -> bool {
        self.pointer.is_down()
    }

    /// Whether the pointer is over it, played or not (a control greyed still says why in its
    /// tooltip).
    pub fn over(&self) -> bool {
        self.pointer.hover()
    }

    /// What the pointer looks like over it: the hand of what can be pressed, or not allowed when
    /// it cannot be played (every button of the editor, of a bar, of a row, of a window).
    pub fn cursor(&self) -> Cursor {
        Cursor::hand(self.disabled)
    }
}

/// A button of text.
pub struct Button;

impl Button {
    /// The width of a button showing `label`.
    pub fn width(text: &Text, look: &Look, label: &str) -> i64 {
        Self::width_with(text, look, (label, ButtonKind::Neutral, None))
    }

    /// The width of a button of `kind` showing `label`, `glyph` before it if any: its words whole, in
    /// the style it draws them.
    pub fn width_with(
        text: &Text,
        look: &Look,
        (label, kind, glyph): (&str, ButtonKind, Option<Icon>),
    ) -> i64 {
        let glyph = glyph.map_or(0, |_| look.glyph_row + look.label_glyph_gap);
        text.width(Self::shape(look, kind).0, label) + glyph + TWICE * look.button_padding
    }

    /// The style of the words of a button of `kind`, and the radius of its corners.
    pub(super) fn shape(look: &Look, kind: ButtonKind) -> (crate::text::Style, i64) {
        match kind {
            ButtonKind::Project => (look.project_button_style, look.radius_small),
            ButtonKind::Neutral | ButtonKind::Primary => (look.button_style, look.radius_middle),
        }
    }

    /// Draws the button of `kind` at `rect` showing `label`.
    pub fn draw(
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (label, kind): (&str, ButtonKind),
        state: &ButtonState,
    ) {
        Self::draw_with(canvas, (text, look), rect, (label, kind, None), state);
    }

    /// Draws the button of `kind` at `rect` showing `label`, `glyph` before it if any (in the ink
    /// of its words, the space of the name of a line from them), the two centred together.
    pub fn draw_with(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (label, kind, glyph): (&str, ButtonKind, Option<Icon>),
        state: &ButtonState,
    ) {
        let disabled = state.disabled;
        let (fill, ink) = match (kind, state.lit()) {
            (ButtonKind::Neutral, false) => (look.surface, look.text),
            (ButtonKind::Neutral, true) => (look.elevated, look.text),
            (ButtonKind::Primary, false) => (look.accent, look.accent_content),
            (ButtonKind::Primary, true) => (look.accent_hover, look.accent_content),
            (ButtonKind::Project, false) => (look.accent, look.accent_content),
            (ButtonKind::Project, true) => (look.project_hover, look.accent_content),
        };
        let (style, radius) = Self::shape(look, kind);
        let edge =
            (kind == ButtonKind::Project).then(|| (look.faded(look.accent, disabled), look.edge));
        paint::rounded(canvas, rect, radius, Some(look.faded(fill, disabled)), edge);
        let ink = look.faded(ink, disabled);
        let lead = glyph.map_or(0, |_| look.glyph_row + look.label_glyph_gap);
        let room = (rect.w - TWICE * look.button_padding - lead).max(0);
        let fitted = text.fit_cut(style, label, room, Cut::End);
        let mut left = rect.centred_x(lead + fitted.width());
        if let Some(icon) = glyph {
            let side = look.glyph_row;
            text.icon(canvas, icon, left, rect.centred_y(side), side, ink);
            left += lead;
        }
        text.draw_fitted(
            canvas,
            (left, text.centred(style, rect.y, rect.h)),
            style,
            ink,
            fitted,
        );
    }
}

/// A square button of a glyph.
pub struct ToolButton;

impl ToolButton {
    /// Draws the button that creates at `rect` (the « + » at the head of a rail): its ground in
    /// the color of creation, darker under the pointer (`hovered`), its glyph of a rail in the
    /// middle.
    pub fn draw_create(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        hovered: bool,
    ) {
        let (ground, hover, glyph) = look.create;
        let ground = if hovered { hover } else { ground };
        canvas.fill_rounded((rect.x, rect.y, rect.w, rect.h), look.radius_middle, ground);
        let side = look.rail_button.1;
        let at = (rect.centred_x(side), rect.centred_y(side));
        text.icon(canvas, Icon::Plus, at.0, at.1, side, glyph);
    }

    /// The side of a button at `host`, and of its glyph.
    pub fn sizes(look: &Look, host: ToolHost) -> (i64, i64) {
        match host {
            ToolHost::Bar => (look.control, look.glyph_bar),
            ToolHost::Header => (look.control, look.glyph_row),
            ToolHost::Row => (look.control_inline, look.glyph_row),
            ToolHost::Rail => look.rail_button,
            ToolHost::Tab => (look.tab_close.0, look.glyph_small),
        }
    }

    /// The rectangle of a button at `host` whose top left is at `x`, `y`.
    pub fn rect(look: &Look, host: ToolHost, (x, y): (i64, i64)) -> Rect {
        let (side, _) = Self::sizes(look, host);
        Rect::new(x, y, side, side)
    }

    /// Draws the button of `icon` at `host` with its top left at `x`, `y`: at rest clear and
    /// muted, under the pointer or `active` on the raised surface in the color of text,
    /// `accented` in the accent; `tone`, if any, colors its glyph (a state). Its glyph comes from
    /// the cache of icons of `text`.
    pub fn draw_kept(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (host, icon): (ToolHost, Icon),
        at: (i64, i64),
        state: &ButtonState,
        flags: (bool, bool, Option<Pixel>),
    ) {
        let (x, y, glyph, ink) = Self::draw_ground(canvas, look, host, at, state, flags);
        text.icon(canvas, icon, x, y, glyph, ink);
    }

    /// Draws the tool of a field of `icon` at `rect` (← 🔍 ↗ of a file): a box in the frame of the
    /// list beside it, the one frame of a field (`paint::field_frame`: its edge, its
    /// surface, its corners); under the pointer no ground, only its glyph in the color of text, as
    /// a list; faded when it cannot be played. The web editor's tool of a field (`SELECT_BOX`).
    pub fn draw_boxed(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (icon, rect): (Icon, Rect),
        state: &ButtonState,
    ) {
        super::paint::field_frame(canvas, look, rect, state.disabled, None);
        let (_, glyph) = Self::sizes(look, ToolHost::Row);
        let ink = if state.lit() { look.text } else { look.muted };
        text.icon(
            canvas,
            icon,
            rect.centred_x(glyph),
            rect.centred_y(glyph),
            glyph,
            look.faded(ink, state.disabled),
        );
    }

    /// The width of the button of a header that writes `label` in `style` after its glyph, if
    /// `glyphed` ([`Self::draw_labelled`]).
    pub fn labelled_width(
        text: &Text,
        look: &Look,
        (style, label): (crate::text::Style, &str),
        glyphed: bool,
    ) -> i64 {
        let (room, gap) = look.labelled_tool;
        let glyph = if glyphed { look.glyph_row + gap } else { 0 };
        TWICE * room + glyph + text.width(style, label)
    }

    /// Draws the button of a header that writes its words in `style` after its glyph, if any, at
    /// `rect` (a menu of filters, the readout of the engine): clear and muted at rest; raised in
    /// the color of text under the pointer or `raised`; `tone`, if any, colors its glyph and its
    /// words (a state). Its words cut short with an ellipsis when the room is short.
    pub fn draw_labelled(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (icon, rect): (Option<Icon>, Rect),
        (style, label): (crate::text::Style, &str),
        state: &ButtonState,
        (raised, tone): (bool, Option<Pixel>),
    ) {
        let glyph = look.glyph_row;
        let (_, _, _, ink) =
            Self::ground_in(canvas, look, (rect, glyph), state, (raised, false, tone));
        let (room, gap) = look.labelled_tool;
        let left = rect.x + room;
        let start = match icon {
            Some(icon) => {
                text.icon(canvas, icon, left, rect.centred_y(glyph), glyph, ink);
                left + glyph + gap
            }
            None => left,
        };
        text.draw_within(
            canvas,
            (start, text.centred(style, rect.y, rect.h)),
            style,
            ink,
            label,
            (rect.right() - room - start).max(0),
            Cut::End,
        );
    }

    /// Draws the ground of the button at `host` with its top left at `at`; gives where its glyph
    /// goes, its side and its ink.
    pub(super) fn draw_ground(
        canvas: &mut Canvas,
        look: &Look,
        host: ToolHost,
        at: (i64, i64),
        state: &ButtonState,
        (active, accented, tone): (bool, bool, Option<Pixel>),
    ) -> (i64, i64, i64, Pixel) {
        let (_, glyph) = Self::sizes(look, host);
        Self::ground_in(
            canvas,
            look,
            (Self::rect(look, host, at), glyph),
            state,
            (active, accented, tone),
        )
    }

    /// Draws the ground of a button filling `rect`, its glyph of `glyph` pixels; gives where its
    /// glyph goes, its side and its ink.
    pub(super) fn ground_in(
        canvas: &mut Canvas,
        look: &Look,
        (rect, glyph): (Rect, i64),
        state: &ButtonState,
        (active, accented, tone): (bool, bool, Option<Pixel>),
    ) -> (i64, i64, i64, Pixel) {
        let disabled = state.disabled;
        let (fill, ink) = if accented {
            (Some(look.accent), look.accent_content)
        } else if active || state.lit() {
            (Some(look.elevated), look.text)
        } else {
            (None, look.muted)
        };
        if let Some(fill) = fill {
            paint::rounded(
                canvas,
                rect,
                look.radius_middle,
                Some(look.faded(fill, disabled)),
                None,
            );
        }
        let ink = match tone {
            Some(tone) if !accented => tone,
            _ => ink,
        };
        (
            rect.centred_x(glyph),
            rect.centred_y(glyph),
            glyph,
            look.faded(ink, disabled),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::click;
    use super::*;

    /// A press held when the button turns greyed is let go as it greys: its release, once the
    /// button can be played again, plays nothing, with or without a press while greyed.
    #[test]
    fn greying_a_button_lets_go_of_the_press_held() {
        let rect = Rect::new(0, 0, 20, 20);
        let [down, up] = click((10.0, 10.0));
        let mut state = ButtonState::AT_REST;
        assert_eq!(state.event(down, rect), Intent::None);
        assert!(state.pressed());
        state.set_disabled(true);
        assert!(!state.pressed(), "the press held is let go");
        state.set_disabled(false);
        assert_eq!(
            state.event(up, rect),
            Intent::None,
            "the lost release plays nothing"
        );
        assert_eq!(state.event(down, rect), Intent::None);
        state.set_disabled(true);
        assert_eq!(state.event(down, rect), Intent::None);
        assert!(!state.pressed(), "a greyed press is not held");
        state.set_disabled(false);
        assert_eq!(
            state.event(up, rect),
            Intent::None,
            "the lost release plays nothing"
        );
        assert_eq!(state.event(down, rect), Intent::None);
        assert_eq!(
            state.event(up, rect),
            Intent::Pressed,
            "a whole click plays again"
        );
    }
}
