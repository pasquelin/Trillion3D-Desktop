//! The capture of a shortcut: a button that shows the keys of a shortcut; a click on it waits for
//! the next combination (in the accent, a sentence that says so): the first key that is not a
//! modifier ends it, a key alone too, Escape as any other; a press away or the focus lost leave
//! it as it was. A combination another command holds is not taken: the host is told which. The
//! keys are written as the system writes a shortcut: Option, Shift, Command, then the key.

use super::{ButtonState, Event, Intent, Key, Look, Mods, Rect, Small, paint};
use crate::canvas::Canvas;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Text};

/// Fixed (structure): the keys of modification a shortcut names: Shift, Command (Control
/// elsewhere) and Option (Alt elsewhere).
pub const MODIFIER_KEYS: usize = 3;

/// The names of the keys, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyWords<'a> {
    /// The names of Shift, Command (Control elsewhere) and Option (Alt elsewhere), in this order;
    /// drawn Command, Option, Shift before the key.
    pub mods: [&'a str; MODIFIER_KEYS],
    /// The names of the keys that are not a letter.
    pub keys: &'a [(Key, &'a str)],
}

/// What the capture of a shortcut means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureIntent {
    /// Nothing to do.
    None,
    /// It waits for the next combination.
    Waiting,
    /// This combination is taken.
    Captured(Key, Mods),
    /// It no longer waits; the shortcut is as it was.
    Cancelled,
    /// This combination is held by the command of this index of the same context: it is not
    /// taken; the host warns, and takes it only if asked to replace.
    Conflict(Key, Mods, usize),
}

/// The state of the capture of a shortcut, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyCapture {
    /// The field, pressed to wait.
    button: ButtonState,
    /// Whether it waits for a combination.
    waiting: bool,
}

impl KeyCapture {
    /// Whether it waits for a combination: then every key goes to it.
    pub fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// Takes `event` for the field at `rect`, no combination held by another command: the tests
    /// play it so.
    #[cfg(test)]
    pub fn event(&mut self, event: Event<'_>, rect: Rect) -> CaptureIntent {
        self.event_against(event, rect, &|_| None)
    }

    /// Takes `event` for the field at `rect`; `held` names the command of the same context that
    /// holds a combination, if one does.
    pub fn event_against(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        held: &dyn Fn((Key, Mods)) -> Option<usize>,
    ) -> CaptureIntent {
        if !self.waiting {
            let pressed = event.is_pointer() && self.button.event(event, rect) == Intent::Pressed;
            if pressed || matches!(event, Event::Key(Key::Enter, _)) {
                self.waiting = true;
                return CaptureIntent::Waiting;
            }
            return CaptureIntent::None;
        }
        // The first key that is not a modifier ends it, Escape as any other; only the focus lost,
        // or a press away, leave it as it was.
        let combination = match event {
            // Control is no part of a combination: no shortcut holds it, as `pressed` in
            // `command.rs` reads none with Control held.
            Event::Key(key, mods) => Some((key, mods.with_control(false))),
            // A key of one character pressed alone or with Shift comes as the text it types.
            Event::Text(typed) => single_key(typed),
            _ => None,
        };
        let ends = match (event, combination) {
            (_, Some((key, mods))) => Some(match held((key, mods)) {
                Some(holder) => CaptureIntent::Conflict(key, mods, holder),
                None => CaptureIntent::Captured(key, mods),
            }),
            (Event::FocusLost, _) => Some(CaptureIntent::Cancelled),
            (Event::Down(point, _), _) if !rect.contains(point) => Some(CaptureIntent::Cancelled),
            _ => None,
        };
        match ends {
            Some(intent) => {
                self.waiting = false;
                self.button.event(Event::FocusLost, rect);
                intent
            }
            None => CaptureIntent::None,
        }
    }

    /// Draws the button at `rect`, as the web editor's button of a shortcut: a quiet button (the
    /// panel's ground, darker under the pointer), in the accent while it waits; `clashing` (its
    /// combination held by another command too), outlined in the danger's color and written in
    /// it, filled with it under the pointer; in its middle, in monospace, the keys of `shortcut`
    /// named by `words`, or `prompt` while it waits, or `help` when it has none (its combination
    /// taken by another command, or never given), which says so.
    pub fn draw_with_help(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, clashing): (Rect, bool),
        (shortcut, words): (Option<(Key, Mods)>, &KeyWords<'_>),
        (prompt, help): (&str, &str),
    ) {
        let disabled = self.button.disabled;
        let lit = self.button.lit();
        let (ground, ink, edge) = match (self.waiting, clashing, lit) {
            (true, _, _) => (look.accent, look.accent_content, None),
            (false, true, true) => (look.danger, look.danger_content, None),
            (false, true, false) => (look.panel, look.danger, Some(look.danger)),
            (false, false, true) => (look.quiet_hover, look.text, None),
            (false, false, false) => (look.panel, look.text, None),
        };
        paint::rounded(
            canvas,
            rect,
            look.radius_small,
            Some(look.faded(ground, disabled)),
            edge.map(|edge| (look.faded(edge, disabled), look.edge)),
        );
        let mut keys = Small::new();
        let words = if self.waiting {
            prompt
        } else if let Some(combination) = shortcut {
            shortcut_words(&mut keys, combination, words);
            keys.as_str()
        } else {
            help
        };
        let style = look.shortcut_style;
        let room = (rect.w - TWICE * look.button_padding).max(0);
        let fitted = text.fit_cut(style, words, room, Cut::End);
        let left = rect.x + (rect.w - fitted.width()) / HALVES;
        text.draw_fitted(
            canvas,
            (left, text.centred(style, rect.y, rect.h)),
            style,
            look.faded(ink, disabled),
            fitted,
        );
    }
}

/// Writes into `out` the combination `key` with `mods`, named by `words`, as the system writes a
/// shortcut: Option, Shift, Command, then the key, its letter in capitals, nothing between them.
pub fn shortcut_words(out: &mut Small, (key, mods): (Key, Mods), words: &KeyWords<'_>) {
    use std::fmt::Write as _;
    let [shift, command, option] = words.mods;
    let held = [
        (mods.alt, option),
        (mods.shift, shift),
        (mods.command, command),
    ];
    // A combination fits the stack; one that would not is left cut rather than failing.
    for (on, word) in held {
        if on {
            let _ = out.write_str(word);
        }
    }
    match key {
        Key::Letter(typed) => {
            let _ = out.write_char(capital_letter(typed));
        }
        other => {
            let name = words
                .keys
                .iter()
                .find(|(named, _)| *named == other)
                .map_or("", |(_, name)| name);
            let _ = out.write_str(name);
        }
    }
}

/// The key `typed` stands for, if it is one character that is not a space nor a control: the
/// letter in its small case ([`small_letter`]), Shift held when it was typed in capitals.
pub fn single_key(typed: &str) -> Option<(Key, Mods)> {
    let character = one_character(typed.chars())?;
    if character.is_whitespace() || character.is_control() {
        return None;
    }
    let letter = small_letter(character);
    let mods = Mods::NONE.with_shift(letter != character);
    Some((Key::Letter(letter), mods))
}

/// The one rule of case of a combination, with [`capital_letter`]: a capture, a key pressed and
/// the words of a shortcut read back all keep a letter in its small case, `U` as `u`, when that
/// small case gives it back in capitals; any other (`ß`, `ı`, `ς`, a sign) stays as it is. So the
/// words of a combination always read back the same letter.
pub fn small_letter(letter: char) -> char {
    match one_character(letter.to_lowercase()) {
        Some(small) if one_character(small.to_uppercase()) == Some(letter) => small,
        _ => letter,
    }
}

/// How the words of a shortcut write `letter`: in capitals, when they give it back in its small
/// case ([`small_letter`]); else as it is.
pub fn capital_letter(letter: char) -> char {
    match one_character(letter.to_uppercase()) {
        Some(capital) if one_character(capital.to_lowercase()) == Some(letter) => capital,
        _ => letter,
    }
}

/// The character `characters` hold, if they hold exactly one.
fn one_character(mut characters: impl Iterator<Item = char>) -> Option<char> {
    let first = characters.next()?;
    characters.next().is_none().then_some(first)
}
