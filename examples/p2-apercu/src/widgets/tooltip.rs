//! The tooltip: one for the whole window. It opens after a delay over the same control, closes at
//! once when the pointer leaves it or reaches another, and at Escape or a scroll. It sits at a
//! side of the control, at an offset, without an arrow, on the surface with its edge and the
//! shadow of what floats, never translucent: the name of the control, its shortcut at the end of
//! that line, and under it the words that explain, wrapped at a width of 42 characters.

use super::{Event, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::text::Text;

/// The side of a control a tooltip sits at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// Above: a horizontal bar.
    Top,
    /// To the right: a line of a menu, a vertical bar.
    Right,
    /// To the left: a field of a row.
    Left,
    /// Below.
    Bottom,
}

/// What a tooltip says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tip<'a> {
    /// The name of the control.
    pub(crate) name: &'a str,
    /// Its shortcut, empty for none.
    pub(crate) shortcut: &'a str,
    /// What it does, or why it cannot be played; empty for nothing more.
    pub(crate) explains: &'a str,
}

/// The state of the tooltip of the window, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tooltip {
    /// The control under the pointer that has a tooltip, by an identity of the caller, and since
    /// when.
    over: Option<(u64, u64)>,
    /// Whether it is shown.
    shown: bool,
}

impl Tooltip {
    /// The pointer is over the control `target` (none: over no control with a tooltip) at `now`,
    /// in milliseconds; another control than before closes it and starts the delay again.
    pub(crate) fn hover(&mut self, target: Option<u64>, now: u64) {
        let same = self.over.map(|(over, _)| over) == target;
        if !same {
            self.over = target.map(|target| (target, now));
            self.shown = false;
        }
    }

    /// Takes `event`: time that passes opens it after the delay; Escape and a scroll close it.
    pub(crate) fn event(&mut self, event: Event<'_>, look: &Look) {
        match event {
            Event::Tick(now) => {
                if let Some((_, since)) = self.over {
                    self.shown |= now.saturating_sub(since) >= look.tooltip_delay;
                }
            }
            Event::Key(Key::Escape, _) | Event::Wheel(..) | Event::Down(..) | Event::FocusLost => {
                self.shown = false;
            }
            _ => {}
        }
    }

    /// Whether it is shown, and over which control.
    pub(crate) fn shown(&self) -> Option<u64> {
        self.over.filter(|_| self.shown).map(|(target, _)| target)
    }

    /// The size of the tooltip saying `tip`, and the width its lines wrap at.
    fn size(text: &Text, look: &Look, tip: &Tip<'_>) -> (i64, i64, i64) {
        let style = look.menu_style;
        let widest = text.width(style, "0") * look.tooltip_chars;
        let (across, down) = look.tooltip_padding;
        let head = text.width(style, tip.name)
            + if tip.shortcut.is_empty() {
                0
            } else {
                look.gap + text.width(look.value_style, tip.shortcut)
            };
        let mut width = head.min(widest);
        let mut lines = 1;
        for (start, end) in wrap(text, look, tip.explains, widest) {
            width = width.max(text.width(style, &tip.explains[start..end]));
            lines += 1;
        }
        let height = lines * text.line_height(style) + 2 * down;
        (width + 2 * across, height, widest)
    }

    /// The rectangle of the tooltip of `size` at `placement` of the control at `anchor`, turned to
    /// the other side when it would leave `bounds`, and kept inside them.
    fn place(
        look: &Look,
        anchor: Rect,
        (width, height): (i64, i64),
        placement: Placement,
        bounds: Rect,
    ) -> Rect {
        let offset = look.tooltip_offset;
        let centered_x = anchor.x + (anchor.w - width) / 2;
        let centered_y = anchor.y + (anchor.h - height) / 2;
        let at = |placement: Placement| match placement {
            Placement::Top => Rect::new(centered_x, anchor.y - offset - height, width, height),
            Placement::Bottom => Rect::new(centered_x, anchor.bottom() + offset, width, height),
            Placement::Left => Rect::new(anchor.x - offset - width, centered_y, width, height),
            Placement::Right => Rect::new(anchor.right() + offset, centered_y, width, height),
        };
        let fits = |rect: Rect| {
            rect.x >= bounds.x
                && rect.y >= bounds.y
                && rect.right() <= bounds.right()
                && rect.bottom() <= bounds.bottom()
        };
        let opposite = match placement {
            Placement::Top => Placement::Bottom,
            Placement::Bottom => Placement::Top,
            Placement::Left => Placement::Right,
            Placement::Right => Placement::Left,
        };
        let mut rect = at(placement);
        if !fits(rect) && fits(at(opposite)) {
            rect = at(opposite);
        }
        rect.x = rect
            .x
            .clamp(bounds.x, (bounds.right() - rect.w).max(bounds.x));
        rect.y = rect
            .y
            .clamp(bounds.y, (bounds.bottom() - rect.h).max(bounds.y));
        rect
    }

    /// Draws the tooltip saying `tip` at `placement` of the control at `anchor`, within `bounds`
    /// (the window), when it is shown.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (anchor, placement): (Rect, Placement),
        tip: &Tip<'_>,
        bounds: Rect,
    ) {
        if !self.shown || self.over.is_none() {
            return;
        }
        let (width, height, widest) = Self::size(text, look, tip);
        let rect = Self::place(look, anchor, (width, height), placement, bounds);
        let (blur, drop) = look.float_shadow;
        paint::shadow(canvas, rect, look.radius_middle, blur, drop, look.shadow);
        paint::rounded(
            canvas,
            rect,
            look.radius_middle,
            Some(look.surface),
            Some((look.border, look.edge)),
        );
        let style = look.menu_style;
        let (across, down) = look.tooltip_padding;
        let left = rect.x + across;
        let line = text.line_height(style);
        let mut top = rect.y + down;
        let shortcut = if tip.shortcut.is_empty() {
            0
        } else {
            text.width(look.value_style, tip.shortcut) + look.gap
        };
        text.draw_within(
            canvas,
            (left, top),
            style,
            look.text,
            tip.name,
            (rect.w - 2 * across - shortcut).max(0),
            crate::text::Cut::End,
        );
        if !tip.shortcut.is_empty() {
            let shortcut_top = top + text.ascent(style) - text.ascent(look.value_style);
            text.draw_right(
                canvas,
                (rect.right() - across, shortcut_top),
                look.value_style,
                look.muted,
                tip.shortcut,
            );
        }
        for (start, end) in wrap(text, look, tip.explains, widest) {
            top += line;
            text.draw(
                canvas,
                (left, top),
                style,
                look.muted,
                &tip.explains[start..end],
            );
        }
    }
}

/// The lines of `words` wrapped at `width` pixels in the style of a tooltip: each its start and
/// end in bytes. A word wider than the width has a line of its own. No allocation.
fn wrap<'w>(
    text: &'w Text,
    look: &'w Look,
    words: &'w str,
    width: i64,
) -> impl Iterator<Item = (usize, usize)> + 'w {
    let style = look.menu_style;
    let mut from = 0;
    std::iter::from_fn(move || {
        let rest = &words[from..];
        let skipped = rest.len() - rest.trim_start().len();
        let start = from + skipped;
        if start >= words.len() {
            return None;
        }
        let mut end = start;
        let mut at = start;
        while at < words.len() {
            let word_end = words[at..]
                .find(char::is_whitespace)
                .map_or(words.len(), |offset| at + offset);
            if end > start && text.width(style, &words[start..word_end]) > width {
                break;
            }
            end = word_end;
            let spaces = words[word_end..].len() - words[word_end..].trim_start().len();
            at = word_end + spaces;
        }
        from = end;
        Some((start, end))
    })
}
