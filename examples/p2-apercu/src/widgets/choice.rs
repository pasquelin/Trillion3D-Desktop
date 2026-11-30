//! One answer out of several, written once: the engine that lights a line under the pointer,
//! chooses on a click released on the line it went down on, and moves the choice by the arrows;
//! and the three faces that wear it: the list of categories of a window ([`super::NavList`]),
//! the buttons side by side of a switch (icons or list, a scope), and the list of rounds (radio).

use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// The engine of one answer out of `count`, the places of the answers given by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Choice {
    /// The answer under the pointer.
    hover: Option<usize>,
    /// The answer the main button went down on.
    down: Option<usize>,
}

impl Choice {
    /// The answer the main button went down on, while it is down.
    pub(crate) fn pressed(&self) -> Option<usize> {
        self.down
    }

    /// The answer under the pointer.
    pub(crate) fn hover(&self) -> Option<usize> {
        self.hover
    }

    /// Takes `event` for `count` answers, the one at `place(index)`; `chosen` is the answer now
    /// (`count` for none: then every click chooses and the keys move nothing).
    /// `next` and `back` are the keys that move the choice (Down and Up for a column, Right and
    /// Left for a row). Gives [`Intent::Chosen`] for a new answer.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (count, place): (usize, impl Fn(usize) -> Rect),
        chosen: usize,
        (next, back): (Key, Key),
    ) -> Intent {
        let under = |point| (0..count).find(|index| place(*index).contains(point));
        match event {
            Event::Move(point, _) => {
                self.hover = under(point);
                Intent::None
            }
            Event::Down(point, _) => {
                self.down = under(point);
                Intent::None
            }
            Event::Up(point, _) => match (self.down.take(), under(point)) {
                (Some(down), Some(up)) if down == up && up != chosen => Intent::Chosen(up),
                _ => Intent::None,
            },
            Event::Key(key, _) if key == next && chosen + 1 < count => Intent::Chosen(chosen + 1),
            Event::Key(key, _) if key == back && chosen > 0 && chosen < count => {
                Intent::Chosen(chosen - 1)
            }
            Event::FocusLost => {
                self.down = None;
                Intent::None
            }
            _ => Intent::None,
        }
    }
}

/// An answer: a glyph, a word, or both.
pub(crate) type Answer<'a> = (Option<Icon>, &'a str);

/// Buttons side by side, one chosen (a switch: icons or list; a scope): the chosen one raised,
/// the others clear and taking the surface under the pointer; the arrows Left and Right move it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Segmented {
    /// The engine.
    choice: Choice,
}

impl Segmented {
    /// What the pointer looks like over it: the hand, each segment being chosen by a click.
    pub(crate) fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// The width of the answer `option`: a square for a glyph alone.
    fn width(text: &Text, look: &Look, (icon, label): Answer<'_>) -> i64 {
        let glyph = icon.map_or(0, |_| look.glyph_row);
        if label.is_empty() {
            return look.control;
        }
        let between = if icon.is_some() { look.gap / 2 } else { 0 };
        2 * look.button_padding + glyph + between + text.width(look.button_style, label)
    }

    /// The place of the answer `index` of `options` in the switch at `rect`.
    fn place(text: &Text, look: &Look, rect: Rect, options: &[Answer<'_>], index: usize) -> Rect {
        let inset = look.edge * 2;
        let x = options[..index]
            .iter()
            .map(|option| Self::width(text, look, *option))
            .sum::<i64>();
        let width = options
            .get(index)
            .map_or(0, |option| Self::width(text, look, *option));
        Rect::new(
            rect.x + inset + x,
            rect.y + inset,
            width,
            rect.h - 2 * inset,
        )
    }

    /// The width of the whole switch of `options`.
    pub(crate) fn total(text: &Text, look: &Look, options: &[Answer<'_>]) -> i64 {
        4 * look.edge
            + options
                .iter()
                .map(|option| Self::width(text, look, *option))
                .sum::<i64>()
    }

    /// Takes `event` for the switch at `rect` of `options`, `chosen` chosen.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        (options, chosen): (&[Answer<'_>], usize),
    ) -> Intent {
        let place = |index| Self::place(text, look, rect, options, index);
        self.choice.event(
            event,
            (options.len(), place),
            chosen,
            (Key::Right, Key::Left),
        )
    }

    /// Draws the switch at `rect` of `options`, `chosen` chosen.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (options, chosen): (&[Answer<'_>], usize),
    ) {
        paint::rounded(canvas, rect, look.radius_middle, Some(look.surface), None);
        for (index, (icon, label)) in options.iter().enumerate() {
            let place = Self::place(text, look, rect, options, index);
            let (ground, ink) = if index == chosen {
                (Some(look.elevated), look.text)
            } else if self.choice.hover() == Some(index) {
                (None, look.text)
            } else {
                (None, look.muted)
            };
            if let Some(ground) = ground {
                paint::rounded(canvas, place, look.radius_small, Some(ground), None);
            }
            let glyph = look.glyph_row;
            let mut x = if label.is_empty() {
                place.x + (place.w - glyph) / 2
            } else {
                place.x + look.button_padding
            };
            if let Some(icon) = icon {
                text.icon(
                    canvas,
                    *icon,
                    x,
                    place.y + (place.h - glyph) / 2,
                    glyph,
                    ink,
                );
                x += glyph + look.gap / 2;
            }
            if !label.is_empty() {
                let style = look.button_style;
                let top = text.centred(style, place.y, place.h);
                text.draw(canvas, (x, top), style, ink, label);
            }
        }
    }
}

/// A column of rounds, one filled: one answer out of a list (a checkbox is the other half, for a
/// list that keeps several). The arrows Up and Down move the answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RadioList {
    /// The engine.
    choice: Choice,
}

impl RadioList {
    /// What the pointer looks like over it: the hand, each answer being chosen by a click.
    pub(crate) fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// The line of the answer `index` of the list at `rect`.
    fn place(look: &Look, rect: Rect, index: usize) -> Rect {
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        Rect::new(rect.x, rect.y + index * look.control, rect.w, look.control)
    }

    /// Takes `event` for the list at `rect` of `options`, `chosen` chosen.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (options, chosen): (&[&str], usize),
    ) -> Intent {
        let place = |index| Self::place(look, rect, index);
        self.choice
            .event(event, (options.len(), place), chosen, (Key::Down, Key::Up))
    }

    /// Draws the list at `rect` of `options`, `chosen` filled.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (options, chosen): (&[&str], usize),
    ) {
        for (index, label) in options.iter().enumerate() {
            let line = Self::place(look, rect, index);
            let side = look.tick;
            let center = ((line.x + side / 2) as f32, (line.y + line.h / 2) as f32);
            let lit = self.choice.hover() == Some(index);
            let edge = if lit { look.accent } else { look.border };
            let round = Rect::new(line.x, line.y + (line.h - side) / 2, side, side);
            paint::rounded(
                canvas,
                round,
                side / 2,
                Some(look.surface),
                Some((edge, look.edge)),
            );
            if index == chosen {
                paint::rounded(canvas, round, side / 2, Some(look.accent), None);
                paint::disc(canvas, center, side as f32 / 6.0, look.accent_content);
            }
            let x = line.x + side + look.gap;
            let top = text.centred(Style::Row, line.y, line.h);
            text.draw_within(
                canvas,
                (x, top),
                Style::Row,
                look.text,
                label,
                (line.right() - x).max(0),
                Cut::End,
            );
        }
    }
}
