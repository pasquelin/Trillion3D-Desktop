//! The tooltip: one for the whole window. It opens after a delay over the same control, closes at
//! once when the pointer leaves it or reaches another, and at Escape or a scroll. It sits at a
//! side of the control, at an offset, without an arrow, in a surface of its own that the pointer
//! goes through, never translucent: the name of the control, its shortcut at the end of
//! that line, and under it the words that explain, wrapped at a width of 42 characters.

use super::empty::{Align, draw_lines, lines_of};
use super::surface::{Closes, Side, Surface, SurfaceKeys};
use super::{Event, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::text::{Cut, Text};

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

/// Whether the system shows the bubbles of help itself (macOS, Windows): there the host gives it
/// the words and the rectangle of each control (their `tip`), and the tooltip of the window opens
/// nothing; elsewhere it is ours.
pub(crate) const SYSTEM_TIPS: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// The state of the tooltip of the window, kept by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tooltip {
    /// The control under the pointer that has a tooltip, by an identity of the caller, and since
    /// when.
    over: Option<(u64, u64)>,
    /// Whether it is shown.
    shown: bool,
    /// Whether it is ours to show: not where the system shows its own.
    pub(crate) drawn: bool,
}

impl Default for Tooltip {
    fn default() -> Self {
        Self {
            over: None,
            shown: false,
            drawn: !SYSTEM_TIPS,
        }
    }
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

    /// Takes `event`: time that passes (`Tick`, the clock of the caller) opens it after the delay;
    /// Escape, a scroll, a press or the loss of the focus close it, and it stays closed over the
    /// same control until the pointer reaches another.
    pub(crate) fn event(&mut self, event: Event<'_>, look: &Look) {
        match event {
            Event::Tick(now) => {
                if let Some((_, since)) = self.over {
                    // A clock behind the start waits.
                    self.shown |= now
                        .checked_sub(since)
                        .is_some_and(|waited| waited >= look.tooltip_delay);
                }
            }
            Event::Key(Key::Escape, _) | Event::Wheel(..) | Event::Down(..) | Event::FocusLost => {
                self.shown = false;
                // No time reaches the end of the clock: closed over this control.
                self.over = self.over.map(|(target, _)| (target, u64::MAX));
            }
            _ => {}
        }
    }

    /// When it opens, on the clock of the caller, if it waits to open: the caller wakes then.
    pub(crate) fn due(&self, look: &Look) -> Option<u64> {
        let (_, since) = self.over.filter(|_| self.drawn && !self.shown)?;
        since.checked_add(look.tooltip_delay)
    }

    /// Whether it is shown, and over which control: never where the system shows its own.
    pub(crate) fn shown(&self) -> Option<u64> {
        self.over
            .filter(|_| self.drawn && self.shown)
            .map(|(target, _)| target)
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
        for (start, end) in lines_of(text, style, tip.explains, widest) {
            width = width.max(text.width(style, &tip.explains[start..end]));
            lines += 1;
        }
        let height = lines * text.line_height(style) + 2 * down;
        (width + 2 * across, height, widest)
    }

    /// What the tooltip saying `tip` at `placement` of the control at `anchor` (in the pixels of
    /// the window) opens over the content, when it is shown: a surface the pointer goes through,
    /// that takes no key, at the middle of its side.
    pub(crate) fn surface(
        &self,
        (text, look): (&Text, &Look),
        (anchor, placement): (Rect, Placement),
        tip: &Tip<'_>,
    ) -> Option<Surface> {
        self.shown()?;
        let (width, height, _) = Self::size(text, look, tip);
        let side = match placement {
            Placement::Top => Side::Above,
            Placement::Bottom => Side::Below,
            Placement::Left => Side::Left,
            Placement::Right => Side::Right,
        };
        Some(Surface {
            anchor,
            side,
            align: Align::Middle,
            gap: look.tooltip_offset,
            size: (width, height),
            least: (width, height),
            keys: SurfaceKeys::Leaves,
            pointer_through: true,
            closes: Closes::ALL,
        })
    }

    /// Draws the tooltip saying `tip` at (0, 0) of the canvas of its surface, `size` large, when
    /// it is shown.
    pub(crate) fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        tip: &Tip<'_>,
        size: (i64, i64),
    ) {
        if self.shown().is_none() {
            return;
        }
        let rect = Rect::new(0, 0, size.0, size.1);
        paint::surface_frame(canvas, look, rect);
        Self::draw_words(canvas, (text, look), tip, rect);
    }

    /// Draws what `tip` says in the tooltip at `rect`.
    fn draw_words(canvas: &mut Canvas, (text, look): (&Text, &Look), tip: &Tip<'_>, rect: Rect) {
        let (_, _, widest) = Self::size(text, look, tip);
        let style = look.menu_style;
        let (across, down) = look.tooltip_padding;
        let left = rect.x + across;
        let top = rect.y + down;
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
            Cut::End,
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
        draw_lines(
            canvas,
            text,
            ((left, top + text.line_height(style)), widest),
            (style, look.muted, Align::Start),
            tip.explains,
        );
    }
}
