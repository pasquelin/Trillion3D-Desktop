//! What a window of the editor shows, as a command reads it (`editor.window.get`): its title, that
//! of its page, the words that explain it, and each part of it that is played, with its name and
//! what it holds. Written by the window when it is drawn, in the same storage each time: a window
//! at rest writes nothing. And what a command asks of a part of one (`editor.window.part.run`), kept
//! until the editor plays it.

use t3dd_controls::widgets::{StopId, StopRole, WindowStop};

/// Between the name of a line and that of a part of it.
const NAME_BREAK: &str = " · ";

/// What a part that is on holds, in words, as a command writes a value on or off.
const ON: &str = "true";
/// See [`ON`].
const OFF: &str = "false";

/// A part of a window that is played.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PartSaid {
    /// Its number in its window: what presses it.
    pub(crate) id: StopId,
    /// What it is ([`StopRole::name`]).
    pub(crate) role: &'static str,
    /// Its name.
    pub(crate) name: String,
    /// What it holds.
    pub(crate) value: String,
    /// Whether it can be played now.
    pub(crate) enabled: bool,
    /// Whether the keys are on it.
    pub(crate) focused: bool,
    /// Whether playing it touches or writes a setting only a person changes (marked `admin`): no
    /// program plays it.
    pub(crate) guarded: bool,
    /// The choices it is picked among, a line each; empty when it names none.
    choices: String,
}

impl PartSaid {
    /// The choices it is picked among, in their order.
    pub(crate) fn choices(&self) -> impl Iterator<Item = &str> {
        self.choices.lines()
    }

    /// Whether `words` can be given to it: typed in it, a number of a rail, one of its choices (or
    /// any, when it names none).
    pub(crate) fn takes(&self, words: &str) -> bool {
        if self.role == StopRole::Field.name() {
            return true;
        }
        if self.role == StopRole::Slider.name() {
            return words.parse::<f64>().is_ok_and(f64::is_finite);
        }
        let picked = [StopRole::Choice, StopRole::List].map(StopRole::name);
        picked.contains(&self.role)
            && (self.choices.is_empty() || self.choices().any(|choice| choice == words))
    }
}

/// What a window shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WindowSaid {
    /// Its title.
    pub(crate) title: String,
    /// The title of its page.
    pub(crate) page: String,
    /// The words that explain its page.
    pub(crate) help: String,
    /// The storage of its parts, and how many it has now.
    parts: Vec<PartSaid>,
    count: usize,
}

impl WindowSaid {
    /// Its parts, in the order Tab walks them.
    pub(crate) fn parts(&self) -> &[PartSaid] {
        self.parts.get(..self.count).unwrap_or_default()
    }

    /// Begins again, in the storage it has: a window of `title`, its page and what explains it, a
    /// paragraph each.
    pub(crate) fn begin(&mut self, title: &str, page: &str, help: &[&str]) {
        self.count = 0;
        for (kept, words) in [(&mut self.title, title), (&mut self.page, page)] {
            kept.clear();
            kept.push_str(words);
        }
        self.help.clear();
        for words in help.iter().filter(|words| !words.is_empty()) {
            if !self.help.is_empty() {
                self.help.push('\n');
            }
            self.help.push_str(words);
        }
    }

    /// Adds the part `stop`, the keys on it (`focused`) or not, of the name `line` and, in that
    /// line, `part`: where what it holds is written.
    pub(crate) fn part(
        &mut self,
        stop: &WindowStop,
        focused: bool,
        (line, part): (&str, &str),
    ) -> &mut String {
        if self.count == self.parts.len() {
            self.parts.push(PartSaid::default());
        }
        let said = &mut self.parts[self.count];
        self.count += 1;
        said.id = stop.id;
        said.role = StopRole::name(stop.role);
        (said.enabled, said.focused, said.guarded) = (stop.enabled, focused, false);
        said.name.clear();
        said.name.push_str(line);
        if !line.is_empty() && !part.is_empty() {
            said.name.push_str(NAME_BREAK);
        }
        said.name.push_str(part);
        said.value.clear();
        said.choices.clear();
        &mut said.value
    }

    /// Adds `words` to the choices of the part added last.
    pub(crate) fn choice(&mut self, words: &str) {
        let last = self.count.checked_sub(1);
        if let Some(said) = last.and_then(|last| self.parts.get_mut(last)) {
            if !said.choices.is_empty() {
                said.choices.push('\n');
            }
            said.choices.push_str(words);
        }
    }

    /// Says that only a person plays the part added last ([`PartSaid::guarded`]).
    pub(crate) fn guard(&mut self) {
        let last = self.count.checked_sub(1);
        if let Some(said) = last.and_then(|last| self.parts.get_mut(last)) {
            said.guarded = true;
        }
    }

    /// Adds the part `stop` that is on or off (`on`), as [`Self::part`].
    pub(crate) fn part_on(&mut self, stop: &WindowStop, focused: bool, name: &str, on: bool) {
        let value = self.part(stop, focused, ("", name));
        value.push_str(if on { ON } else { OFF });
    }
}

/// A part of a window a command plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PartAsk {
    /// The name of its window.
    pub(crate) window: String,
    pub(crate) part: StopId,
    /// The words the part had for whoever asked: another part at its number since is not played.
    pub(crate) name: Option<String>,
    /// The words given to it; none: it is pressed.
    pub(crate) words: Option<String>,
    /// Whether a person asks it, a program otherwise.
    pub(crate) person: bool,
}

/// Why a part asked is not played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PartRefusal {
    /// No window of that name is open.
    Window,
    /// The window has no such part, or none that can be played now, or it has another name.
    Part,
    /// It takes no such words.
    Words,
    /// Only a person plays it ([`PartSaid::guarded`]).
    Person,
}

/// What every window open shows, by its name, and the parts of them commands ask to play.
#[derive(Debug, Clone, Default)]
pub(crate) struct WindowsSaid {
    open: Vec<(String, WindowSaid)>,
    /// The parts to play, in the order they were asked.
    pub(crate) asked: Vec<PartAsk>,
}

impl WindowsSaid {
    /// What the window `name` shows, to be written: added when it was not open.
    pub(crate) fn of(&mut self, name: &str) -> &mut WindowSaid {
        let at = self.open.iter().position(|(known, _)| known == name);
        let at = at.unwrap_or_else(|| {
            self.open.push((name.to_owned(), WindowSaid::default()));
            self.open.len() - 1
        });
        &mut self.open[at].1
    }

    /// The window `name` closed.
    pub(crate) fn close(&mut self, name: &str) {
        self.open.retain(|(known, _)| known != name);
    }

    /// The window and the part `ask` asks, as the window shows them now: read when the command is
    /// called, and again when its part is played.
    pub(crate) fn find(&self, ask: &PartAsk) -> Result<(&WindowSaid, &PartSaid), PartRefusal> {
        let (_, window) = self
            .iter()
            .find(|(name, _)| *name == ask.window)
            .ok_or(PartRefusal::Window)?;
        let named = |part: &PartSaid| ask.name.as_ref().is_none_or(|name| *name == part.name);
        let part = window
            .parts()
            .iter()
            .find(|part| part.id == ask.part && part.enabled && named(part))
            .ok_or(PartRefusal::Part)?;
        if part.guarded && !ask.person {
            return Err(PartRefusal::Person);
        }
        match ask.words.as_deref() {
            Some(words) if !part.takes(words) => Err(PartRefusal::Words),
            _ => Ok((window, part)),
        }
    }

    /// Every window open: its name, what it shows.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &WindowSaid)> {
        self.open.iter().map(|(name, said)| (name.as_str(), said))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::widgets::Rect;

    #[test]
    fn a_window_is_said_again_in_its_storage_with_only_the_parts_it_has_now() {
        let stop = |item| WindowStop {
            id: StopId::new(4, item),
            role: StopRole::Check,
            rect: Rect::default(),
            enabled: true,
            scrolls: true,
        };
        let mut said = WindowSaid::default();
        said.begin("Settings", "Scene", &["What it is.", "", "More."]);
        said.part(&stop(0), true, ("Sky", "None")).push_str("true");
        said.part(&stop(1), false, ("Sky", ""));
        assert_eq!(said.help, "What it is.\nMore.");
        let [first, second] = said.parts() else {
            panic!("two parts");
        };
        assert_eq!(
            (first.name.as_str(), first.value.as_str()),
            ("Sky · None", "true")
        );
        assert_eq!((second.name.as_str(), second.focused), ("Sky", false));
        said.begin("Settings", "", &[]);
        said.part(&stop(0), false, ("", "Add"));
        said.choice("One");
        said.choice("Two");
        assert_eq!(
            said.parts()[0].choices().collect::<Vec<_>>(),
            ["One", "Two"]
        );
        assert_eq!(said.parts().len(), 1);
        assert_eq!(
            (
                said.parts()[0].name.as_str(),
                said.parts()[0].value.as_str()
            ),
            ("Add", "")
        );
    }
}
