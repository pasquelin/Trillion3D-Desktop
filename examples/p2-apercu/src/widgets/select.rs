//! A list to choose from: closed, it looks like a field showing the choice and a small chevron at
//! its end; a click opens its menu under it (over it when the room below is short), each line the
//! height of a control, the chosen one ticked, the one under the pointer or the keys in the accent.
//! A click on a line chooses it; Escape, a click outside or the loss of the focus close it. The
//! arrows move through the lines and Enter chooses. The menu is drawn by [`Select::draw_menu`],
//! after everything else, so that it lies over it.

use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Text};

/// The state of a list, kept by the caller with the index chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Select {
    /// Whether its menu is open.
    open: bool,
    /// The line lit, under the pointer or the keys.
    lit: Option<usize>,
    /// Whether the main button went down on a line of the open menu.
    down_in_menu: bool,
    /// Whether the pointer is over the field.
    hover: bool,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl Select {
    /// Whether its menu is open.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else {
            Cursor::Pointer
        }
    }

    /// The rectangle of the menu of `count` lines for the field at `rect`, within `bounds` (the
    /// window): under the field, or over it when the room below is short.
    pub(crate) fn menu_rect(look: &Look, rect: Rect, count: usize, bounds: Rect) -> Rect {
        let count = i64::try_from(count).unwrap_or(i64::MAX).max(1);
        let height = 2 * look.menu_padding + count * look.control + (count - 1) * look.menu_gap;
        let below = rect.bottom() + look.menu_gap;
        let y = if below + height > bounds.bottom() && rect.y - look.menu_gap - height >= bounds.y {
            rect.y - look.menu_gap - height
        } else {
            below
        };
        Rect::new(rect.x, y, rect.w, height)
    }

    /// The line of the menu `menu` under the point `point`, of `count` lines.
    fn line_at(look: &Look, menu: Rect, count: usize, point: (f32, f32)) -> Option<usize> {
        if !menu.contains(point) {
            return None;
        }
        let offset = point.1 - (menu.y + look.menu_padding) as f32;
        let pitch = (look.control + look.menu_gap) as f32;
        let line = (offset / pitch).floor();
        (line >= 0.0)
            .then_some(line as usize)
            .filter(|line| *line < count)
    }

    /// Takes `event` for the list at `rect` of `options`, `chosen` chosen, within `bounds`;
    /// gives [`Intent::Opened`], [`Intent::Chosen`] or [`Intent::Closed`].
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        (options, chosen): (&[&str], usize),
        bounds: Rect,
    ) -> Intent {
        if self.disabled {
            return self.close();
        }
        let menu = Self::menu_rect(look, rect, options.len(), bounds);
        match event {
            Event::Down(point, _) => {
                if self.open {
                    if menu.contains(point) {
                        self.down_in_menu = true;
                        return Intent::None;
                    }
                    return self.close();
                }
                if rect.contains(point) {
                    self.open = true;
                    self.lit = Some(chosen);
                    return Intent::Opened;
                }
                Intent::None
            }
            Event::Move(point, _) => {
                self.hover = rect.contains(point);
                if self.open
                    && let Some(line) = Self::line_at(look, menu, options.len(), point)
                {
                    self.lit = Some(line);
                }
                Intent::None
            }
            Event::Up(point, _) => {
                if !std::mem::take(&mut self.down_in_menu) {
                    return Intent::None;
                }
                match Self::line_at(look, menu, options.len(), point) {
                    Some(line) => self.choose(line),
                    None => Intent::None,
                }
            }
            Event::Key(key, _) => match (self.open, key) {
                (false, Key::Enter | Key::Space | Key::Down | Key::Up) => {
                    self.open = true;
                    self.lit = Some(chosen);
                    Intent::Opened
                }
                (true, Key::Down) => {
                    let last = options.len().saturating_sub(1);
                    self.lit = Some(self.lit.map_or(0, |line| (line + 1).min(last)));
                    Intent::None
                }
                (true, Key::Up) => {
                    self.lit = Some(self.lit.map_or(0, |line| line.saturating_sub(1)));
                    Intent::None
                }
                (true, Key::Enter | Key::Space) => match self.lit {
                    Some(line) if line < options.len() => self.choose(line),
                    _ => self.close(),
                },
                (true, Key::Escape | Key::Tab) => self.close(),
                _ => Intent::None,
            },
            Event::FocusLost | Event::Wheel(..) => self.close(),
            _ => Intent::None,
        }
    }

    /// Closes the menu, giving [`Intent::Closed`] if it was open.
    fn close(&mut self) -> Intent {
        self.down_in_menu = false;
        if std::mem::take(&mut self.open) {
            Intent::Closed
        } else {
            Intent::None
        }
    }

    /// Chooses the line `line` and closes the menu.
    fn choose(&mut self, line: usize) -> Intent {
        self.open = false;
        self.down_in_menu = false;
        Intent::Chosen(line)
    }

    /// Draws the field of the list at `rect`, showing `label`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        label: &str,
    ) {
        let disabled = self.disabled;
        paint::rounded(
            canvas,
            rect,
            look.radius_small,
            Some(look.faded(look.surface, disabled)),
            Some((look.faded(look.border, disabled), look.edge)),
        );
        let side = look.glyph_small;
        let chevron_x = rect.right() - look.button_padding - side;
        icons::draw(
            canvas,
            Icon::ChevronDown,
            chevron_x,
            rect.y + (rect.h - side) / 2,
            side,
            look.faded(look.muted, disabled),
        );
        let style = look.field_style;
        let left = rect.x + look.button_padding;
        text.draw_within(
            canvas,
            (left, text.centred(style, rect.y, rect.h)),
            style,
            look.faded(look.text, disabled),
            label,
            (chevron_x - look.gap - left).max(0),
            Cut::End,
        );
    }

    /// Draws the open menu of the list at `rect` with `options`, `chosen` ticked, within `bounds`;
    /// nothing when it is closed.
    pub(crate) fn draw_menu(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (options, chosen): (&[&str], usize),
        bounds: Rect,
    ) {
        if !self.open {
            return;
        }
        let menu = Self::menu_rect(look, rect, options.len(), bounds);
        let (blur, drop) = look.float_shadow;
        paint::shadow(canvas, menu, look.radius_large, blur, drop, look.shadow);
        paint::rounded(
            canvas,
            menu,
            look.radius_large,
            Some(look.surface),
            Some((look.border, look.edge)),
        );
        let style = look.menu_style;
        let side = look.glyph_small;
        let column = look.glyph_row;
        for (line, option) in options.iter().enumerate() {
            let index = i64::try_from(line).unwrap_or(i64::MAX);
            let row = Rect::new(
                menu.x + look.menu_padding,
                menu.y + look.menu_padding + index * (look.control + look.menu_gap),
                menu.w - 2 * look.menu_padding,
                look.control,
            );
            let lit = self.lit == Some(line);
            if lit {
                paint::rounded(canvas, row, look.radius_middle, Some(look.accent), None);
            }
            let ink = if lit { look.accent_content } else { look.text };
            let left = row.x + look.field_padding;
            if line == chosen {
                icons::draw(
                    canvas,
                    Icon::Check,
                    left + (column - side) / 2,
                    row.y + (row.h - side) / 2,
                    side,
                    ink,
                );
            }
            let label_x = left + column + look.field_padding;
            text.draw_within(
                canvas,
                (label_x, text.centred(style, row.y, row.h)),
                style,
                ink,
                option,
                (row.right() - look.field_padding - label_x).max(0),
                Cut::End,
            );
        }
    }
}
