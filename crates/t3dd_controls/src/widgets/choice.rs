//! One answer out of several, written once: the engine that lights a line under the pointer,
//! chooses on a click released on the line it went down on, and moves the choice by the arrows;
//! and what an answer is. The list of categories of a window ([`super::NavList`]), the tabs and
//! the list of rounds of a window ([`RadioList`]) wear it.

use super::empty::{Align, draw_lines, lines_height};
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Text};

/// The engine of one answer out of `count`, the places of the answers given by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// The answer under the pointer.
    hover: Option<usize>,
    /// The answer the main button went down on.
    down: Option<usize>,
}

impl Choice {
    /// The answer the main button went down on, while it is down.
    pub fn pressed(&self) -> Option<usize> {
        self.down
    }

    /// Lets go of the press, the answer under the pointer still lit: a press another part took
    /// (the chevron of a page), or one away from the answers.
    pub fn let_go(&mut self) {
        self.down = None;
    }

    /// Lights `hover` as the answer under the pointer, the press kept: the answers moved under a
    /// pointer that stays (scrolled by the wheel), or under one whose place is not known (by the
    /// keys: `None`).
    pub fn light(&mut self, hover: Option<usize>) {
        self.hover = hover;
    }

    /// The answer under the pointer.
    pub fn hover(&self) -> Option<usize> {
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
        keys: (Key, Key),
    ) -> Intent {
        let under = |point| (0..count).find(|index| place(*index).contains(point));
        self.event_under(event, (count, under), chosen, keys)
    }

    /// Takes `event` as [`Self::event`] does, `under` giving the answer under a point: for
    /// answers whose places are found together, in one pass.
    pub(crate) fn event_under(
        &mut self,
        event: Event<'_>,
        (count, under): (usize, impl Fn((f32, f32)) -> Option<usize>),
        chosen: usize,
        (next, back): (Key, Key),
    ) -> Intent {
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
            // The window no longer active: nothing stays pressed nor lit.
            Event::FocusLost => {
                self.down = None;
                self.hover = None;
                Intent::None
            }
            _ => Intent::None,
        }
    }
}

impl Choice {
    /// Takes `event` as [`Self::event_under`] does, for answers in a row some of which cannot be
    /// chosen now (`playable` says which can): the pointer finds none of those; `next` and `back`
    /// move to the next answer that can be chosen, going round from the last to the first (and
    /// back), Home and End to the first and the last that can. Gives [`Intent::Chosen`] for a new
    /// answer.
    pub(crate) fn event_walking(
        &mut self,
        event: Event<'_>,
        (count, under, playable): (
            usize,
            impl Fn((f32, f32)) -> Option<usize>,
            impl Fn(usize) -> bool,
        ),
        chosen: usize,
        (next, back): (Key, Key),
    ) -> Intent {
        let Event::Key(key, _) = event else {
            let under = |point| under(point).filter(|index| playable(*index));
            return self.event_under(event, (count, under), chosen, (next, back));
        };
        // From the answer chosen, one step at a time, round the row.
        let round =
            |steps: &dyn Fn(usize) -> usize| (1..=count).map(steps).find(|at| playable(*at));
        let target = match key {
            Key::Home => (0..count).find(|at| playable(*at)),
            Key::End => (0..count).rev().find(|at| playable(*at)),
            _ if key == next => round(&|step| (chosen + step) % count),
            _ if key == back => round(&|step| (chosen + count - step % count) % count),
            _ => None,
        };
        target
            .filter(|at| *at != chosen)
            .map_or(Intent::None, Intent::Chosen)
    }
}

/// An answer: a glyph, a word, or both.
pub type Answer<'a> = (Option<Icon>, &'a str);

/// An answer of a list of rounds: its name, and what it does, said under it.
pub type Round<'a> = (&'a str, &'a str);

/// A question a window asks, its answers in a column of rounds, one filled: one answer out of a
/// list (a box to check is the other half, for a list that keeps several). Each answer on a line
/// of its own: its round, its name, what it does under it in the words that explain (wrapped, no
/// wider than a legend), a rule between two lines. A click on a line chooses it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RadioList {
    /// The engine.
    choice: Choice,
}

impl RadioList {
    /// Where the words of a line at `line` start, and how wide they may be.
    fn words(look: &Look, line: Rect) -> (i64, i64) {
        let x = line.x + look.tick + look.gap;
        (x, (line.right() - x).max(0))
    }

    /// The height of the line of `round` in a list `width` wide.
    fn line_height(text: &Text, look: &Look, width: i64, (_, about): Round<'_>) -> i64 {
        let (_, words) = Self::words(look, Rect::new(0, 0, width, 0));
        let style = look.caption.1;
        let help = lines_height(text, style, about, words.min(look.legend_width));
        TWICE * look.setting_padding
            + (text.line_height(style) + help).max(look.round.0 + look.tick)
    }

    /// The height of the list of `rounds` `width` wide.
    pub fn height(text: &Text, look: &Look, width: i64, rounds: &[Round<'_>]) -> i64 {
        rounds
            .iter()
            .map(|round| Self::line_height(text, look, width, *round))
            .sum()
    }

    /// The lines of the list of `rounds` at `rect`, one under the other, each laid once: the one
    /// walk of the drawing, the hits and the pointer.
    fn lines<'a>(
        (text, look): (&'a Text, &'a Look),
        rect: Rect,
        rounds: &'a [Round<'a>],
    ) -> impl Iterator<Item = (Rect, Round<'a>)> + 'a {
        rounds.iter().scan(rect.y, move |top, round| {
            let line = Rect::new(
                rect.x,
                *top,
                rect.w,
                Self::line_height(text, look, rect.w, *round),
            );
            *top = line.bottom();
            Some((line, *round))
        })
    }

    /// The answer of the list of `rounds` at `rect` whose line holds `point`, and its line: the
    /// lines above it laid once each, none under it.
    fn under(
        (text, look): (&Text, &Look),
        rect: Rect,
        rounds: &[Round<'_>],
        point: (f32, f32),
    ) -> Option<(usize, Rect)> {
        Self::lines((text, look), rect, rounds)
            .take_while(|(line, _)| line.y as f32 <= point.1)
            .enumerate()
            .find(|(_, (line, _))| line.contains(point))
            .map(|(index, (line, _))| (index, line))
    }

    /// The round of the line at `line`.
    fn round(look: &Look, line: Rect) -> Rect {
        let top = line.y + look.setting_padding + look.round.0;
        Rect::new(line.x, top, look.tick, look.tick)
    }

    /// What the pointer looks like over `point` of the list of `rounds` at `rect`: the hand over a
    /// round, the arrow elsewhere, over its words too (a click on them chooses all the same), as
    /// the web editor's.
    pub fn cursor_at(
        (text, look): (&Text, &Look),
        rect: Rect,
        rounds: &[Round<'_>],
        point: (f32, f32),
    ) -> Cursor {
        let under = Self::under((text, look), rect, rounds, point);
        if under.is_some_and(|(_, line)| Self::round(look, line).contains(point)) {
            Cursor::Pointer
        } else {
            Cursor::Default
        }
    }

    /// Takes `event` for the list of `rounds` at `rect`, `chosen` chosen: a click on a line gives
    /// [`Intent::Chosen`] for it.
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        (rounds, chosen): (&[Round<'_>], usize),
    ) -> Intent {
        let under = |point| Self::under((text, look), rect, rounds, point).map(|(index, _)| index);
        self.choice
            .event_under(event, (rounds.len(), under), chosen, (Key::Down, Key::Up))
    }

    /// Draws the list of `rounds` at `rect`, `chosen` filled: its edge and its dot in the color of
    /// text; the others edged at rest.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (rounds, chosen): (&[Round<'_>], usize),
    ) {
        let style = look.caption.1;
        let (_, dot, rest) = look.round;
        for (index, (line, (name, about))) in Self::lines((text, look), rect, rounds).enumerate() {
            let at = Self::round(look, line);
            let filled = index == chosen;
            let edge = if filled { look.text } else { rest };
            paint::rounded(canvas, at, at.w / HALVES, None, Some((edge, look.edge)));
            if filled {
                let (x, y) = at.centre();
                let middle = (x as f32, y as f32);
                paint::disc(canvas, middle, at.w as f32 * dot, look.text);
            }
            let (x, width) = Self::words(look, line);
            let top = line.y + look.setting_padding;
            text.draw_within(canvas, (x, top), style, look.text, name, width, Cut::End);
            draw_lines(
                canvas,
                text,
                (
                    (x, top + text.line_height(style)),
                    width.min(look.legend_width),
                ),
                (style, look.caption.0, Align::Start),
                about,
            );
            // A rule under every line but the last.
            if index + 1 < rounds.len() {
                canvas.fill(
                    line.x,
                    line.bottom() - look.edge,
                    line.w,
                    look.edge,
                    look.border,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{self, NONE};
    use super::*;

    #[test]
    fn no_answer_stays_lit_once_the_pointer_or_the_window_is_gone() {
        let line = Rect::new(0, 0, 100, 20);
        let place = |_| line;
        let keys = (Key::Down, Key::Up);
        let mut choice = Choice::default();
        for gone in [Event::FocusLost, crate::widgets::pointer_gone(NONE)] {
            choice.event(Event::Move((10.0, 10.0), NONE), (1, place), 0, keys);
            assert_eq!(choice.hover(), Some(0), "lit under the pointer");
            choice.event(gone, (1, place), 0, keys);
            assert_eq!(choice.hover(), None, "{gone:?}");
        }
    }

    /// The fault: a row walked by the keys stopping at its end, or landing on an answer that
    /// cannot be chosen; Home and End missing. Five answers, the second and the last greyed.
    #[test]
    fn a_row_walked_by_the_keys_goes_round_and_passes_over_what_cannot_be_chosen() {
        let playable = |index: usize| index != 1 && index != 4;
        let nowhere = |_| None;
        let mut choice = Choice::default();
        let mut key = |key, chosen| {
            choice.event_walking(
                Event::Key(key, NONE),
                (5, nowhere, playable),
                chosen,
                (Key::Right, Key::Left),
            )
        };
        assert_eq!(
            key(Key::Right, 0),
            Intent::Chosen(2),
            "the greyed passed over"
        );
        assert_eq!(key(Key::Right, 3), Intent::Chosen(0), "round from the end");
        assert_eq!(key(Key::Left, 0), Intent::Chosen(3), "round from the start");
        assert_eq!(key(Key::Home, 3), Intent::Chosen(0));
        assert_eq!(key(Key::End, 0), Intent::Chosen(3));
        assert_eq!(key(Key::Home, 0), Intent::None, "already there");
        assert_eq!(key(Key::Up, 0), Intent::None, "not a key of the row");
    }

    /// The fault: an answer that cannot be chosen lit or chosen by the pointer.
    #[test]
    fn the_pointer_finds_no_answer_that_cannot_be_chosen() {
        let playable = |index: usize| index != 1;
        let under = |point: (f32, f32)| Some(point.0 as usize / 10);
        let mut choice = Choice::default();
        let mut play =
            |event| choice.event_walking(event, (3, under, playable), 0, (Key::Right, Key::Left));
        play(Event::Down((15.0, 1.0), NONE));
        assert_eq!(play(Event::Up((15.0, 1.0), NONE)), Intent::None);
        play(Event::Down((25.0, 1.0), NONE));
        assert_eq!(play(Event::Up((25.0, 1.0), NONE)), Intent::Chosen(2));
    }

    #[test]
    fn a_list_of_rounds_lays_each_of_its_lines_once_to_find_the_one_under_the_pointer() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        // The font of dots counts no layout: without the font of the system, nothing to see.
        if !text.smooth() {
            return;
        }
        let rounds: [Round<'_>; 6] = [("Une", "La première"); 6];
        let width = 400;
        // Its height lays each of its lines once: no more for the pointer over the last.
        let before = text.laid();
        let rect = Rect::new(0, 0, width, RadioList::height(&text, &look, width, &rounds));
        let once = text.laid() - before;
        assert!(once > 0, "the work of a layout counted");
        let last = (20.0, (rect.bottom() - 2) as f32);
        let laid = |play: &mut dyn FnMut()| {
            let before = text.laid();
            play();
            text.laid() - before
        };
        let mut list = RadioList::default();
        let moved = laid(&mut || {
            list.event(Event::Move(last, NONE), (&text, &look), rect, (&rounds, 0));
        });
        assert_eq!(list.choice.hover(), Some(5));
        assert!(
            moved <= once,
            "{moved} texts laid, {once} for every line once"
        );
        let pointed = laid(&mut || {
            RadioList::cursor_at((&text, &look), rect, &rounds, last);
        });
        assert!(
            pointed <= once,
            "{pointed} texts laid, {once} for every line once"
        );
    }
}
