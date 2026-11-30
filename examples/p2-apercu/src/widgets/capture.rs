//! The capture of a shortcut: a field that shows the keys of a shortcut; a click on it waits for
//! the next combination (its edge in the accent, a sentence that says so), which it gives; Escape,
//! a press away or the focus lost leave it as it was. The keys are drawn as every shortcut is.

use super::{ButtonState, Event, Intent, Key, Look, Mods, Rect, Small, draw_keys, paint};
use crate::canvas::Canvas;
use crate::text::{Cut, Text};

/// The names of the keys, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyWords<'a> {
    /// The names of Shift, Command (Control elsewhere) and Option (Alt elsewhere), written in
    /// this order before the key.
    pub(crate) mods: [&'a str; 3],
    /// The names of the keys that are not a letter.
    pub(crate) keys: &'a [(Key, &'a str)],
}

/// What the capture of a shortcut means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureIntent {
    /// Nothing to do.
    None,
    /// It waits for the next combination.
    Waiting,
    /// This combination is taken.
    Captured(Key, Mods),
    /// It no longer waits; the shortcut is as it was.
    Cancelled,
}

/// The state of the capture of a shortcut, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeyCapture {
    /// The field, pressed to wait.
    button: ButtonState,
    /// Whether it waits for a combination.
    waiting: bool,
}

impl KeyCapture {
    /// Whether it waits for a combination: then every key goes to it.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// Takes `event` for the field at `rect`.
    pub(crate) fn event(&mut self, event: Event<'_>, rect: Rect) -> CaptureIntent {
        if !self.waiting {
            let pressed = event.is_pointer() && self.button.event(event, rect) == Intent::Pressed;
            if pressed || matches!(event, Event::Key(Key::Enter, _)) {
                self.waiting = true;
                return CaptureIntent::Waiting;
            }
            return CaptureIntent::None;
        }
        let ends = match event {
            Event::Key(Key::Escape, _) | Event::FocusLost => Some(CaptureIntent::Cancelled),
            Event::Key(key, mods) => Some(CaptureIntent::Captured(key, mods)),
            // A key of one character pressed alone or with Shift comes as the text it types.
            Event::Text(typed) => {
                single_key(typed).map(|(key, mods)| CaptureIntent::Captured(key, mods))
            }
            Event::Down(point, _) if !rect.contains(point) => Some(CaptureIntent::Cancelled),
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

    /// Draws the field at `rect`: the keys of `shortcut` named by `words`, or `prompt` while it
    /// waits.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (shortcut, words, prompt): (Option<(Key, Mods)>, &KeyWords<'_>, &str),
    ) {
        let edge = self.waiting.then_some(look.accent);
        paint::field_frame(canvas, look, rect, self.button.disabled, edge);
        let x = rect.x + look.field_padding;
        if self.waiting {
            let style = look.field_style;
            let top = text.centred(style, rect.y, rect.h);
            let room = (rect.w - 2 * look.field_padding).max(0);
            text.draw_within(canvas, (x, top), style, look.muted, prompt, room, Cut::End);
            return;
        }
        if let Some((key, mods)) = shortcut {
            draw_combination(canvas, (text, look), (x, rect), (key, mods), words);
        }
    }
}

/// The key `typed` stands for, if it is one character that is not a space nor a control: the
/// letter in its small case, Shift held when it was typed in capitals.
fn single_key(typed: &str) -> Option<(Key, Mods)> {
    let mut characters = typed.chars();
    let character = characters.next()?;
    if characters.next().is_some() || character.is_whitespace() || character.is_control() {
        return None;
    }
    let mut small = character.to_lowercase();
    let letter = match (small.next(), small.next()) {
        (Some(letter), None) => letter,
        _ => character,
    };
    let mods = Mods {
        shift: letter != character,
        ..Mods::default()
    };
    Some((Key::Letter(letter), mods))
}

/// Draws the combination `key` with `mods`, named by `words`, from `x` in the middle of `row`:
/// the keys held, then the key; gives the width drawn.
pub(crate) fn draw_combination(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (x, row): (i64, Rect),
    (key, mods): (Key, Mods),
    words: &KeyWords<'_>,
) -> i64 {
    let mut letter = Small::new();
    let name = match key {
        Key::Letter(typed) => {
            use std::fmt::Write as _;
            // One letter fits the stack; a failure leaves it unnamed rather than cut.
            if typed
                .to_uppercase()
                .try_for_each(|upper| letter.write_char(upper))
                .is_err()
            {
                letter = Small::new();
            }
            letter.as_str()
        }
        other => words
            .keys
            .iter()
            .find(|(named, _)| *named == other)
            .map_or("", |(_, name)| name),
    };
    let held = [mods.shift, mods.command, mods.alt];
    let mut names = [""; 4];
    let mut count = 0;
    for (on, word) in held.iter().zip(words.mods) {
        if *on {
            names[count] = word;
            count += 1;
        }
    }
    names[count] = name;
    draw_keys(canvas, (text, look), (x, row), &names[..=count])
}
