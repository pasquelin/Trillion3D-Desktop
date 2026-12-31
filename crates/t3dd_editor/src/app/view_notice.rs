//! What the 3D view says over itself, said in the log too, and to a program by `editor.state.get`:
//! why the engine does not draw it, and what to do; else that its project is paused, another chosen;
//! else the letters no font has, a box standing in the place of each.

use std::sync::Arc;

use t3dd_controls::text::{Style, Text};
use t3dd_controls::widgets::{Look, MeasurePill, Notice, Rect};

use super::{LogLevel, LogTopic, Running};
use crate::display::Undrawn;
use crate::labels::{Label, Language};

/// The letters no font has, as the notice says them.
#[derive(Debug, Default)]
struct Letters {
    /// The writings that lack, a bit each ([`Text::lacking`]).
    writings: u32,
    /// Every writing said since the opening, a bit each: one said is not said again when the fonts
    /// asked change and it lacks still.
    said: u32,
    /// The language of the window the words were written for; none before any lacked.
    asked: Option<Language>,
    /// The language they were said in: that of the window, English when the fonts have not its own
    /// letters.
    language: Option<Language>,
    /// What lacks, and what to do; empty while none lacks.
    words: String,
    /// Whether the person put the notice away, by a press in the view: until another writing lacks.
    away: bool,
}

impl Letters {
    /// Whether the notice shows them.
    fn shown(&self) -> bool {
        self.writings != 0 && !self.away
    }

    /// Takes the writings `text` lacks, said in `language`: whether the words are others than those
    /// said, and whether they name a writing never said. One read and no more while nothing changes.
    fn follow(&mut self, text: &Text, language: Language) -> (bool, bool) {
        let writings = text.lacking();
        if writings == self.writings && (writings == 0 || self.asked == Some(language)) {
            return (false, false);
        }
        self.asked = Some(language);
        // The words themselves must be read.
        let read = [Label::LettersLacking, Label::LettersLackingHelp]
            .iter()
            .all(|label| text.has_letters(Style::Row, label.text(language)));
        let spoken = if read { language } else { Language::English };
        self.language = Some(spoken);
        // Those the words of the notice lacked are among them.
        self.writings = text.lacking();
        let more = self.writings & !self.said != 0;
        self.said |= self.writings;
        self.away &= !more;
        self.words.clear();
        if self.writings != 0 {
            text.write_lacking(&mut self.words);
            self.words.push_str(". ");
            self.words.push_str(Label::LettersLackingHelp.text(spoken));
        }
        (true, more)
    }

    /// What lacks, in a sentence, for a window in `language`.
    fn title(&self, language: Language) -> &'static str {
        Label::LettersLacking.text(self.language.unwrap_or(language))
    }
}

/// The notice of the 3D view, and where it lies.
#[derive(Debug, Default)]
pub(super) struct ViewNotice {
    /// Why the engine does not draw the view; none while it does, or is not to.
    shown: Option<Arc<Undrawn>>,
    /// The reason written last in the log: once, until it is another.
    logged: Option<Undrawn>,
    /// The language it was said in last.
    language: Option<Language>,
    /// Whether the project is paused, another window of the editor chosen since.
    paused: bool,
    /// The letters no font has.
    letters: Letters,
    /// Its words, as last written.
    words: String,
    /// Its card, and the widest it could be; none while it does not show, or the view is too small.
    card: Option<(Rect, i64)>,
}

impl ViewNotice {
    /// Takes the reason `now`: whether it is to say, another or in another `language`.
    fn follow(&mut self, now: Option<Arc<Undrawn>>, language: Language) -> bool {
        let spoken = self.language.replace(language) == Some(language);
        if self.shown == now && (spoken || now.is_none()) {
            return false;
        }
        self.shown = now;
        true
    }

    /// The reason to write in the log, if it was not yet.
    fn reason_to_log(&mut self) -> Option<Undrawn> {
        let why = self.shown.as_deref()?;
        if self.logged.as_ref() == Some(why) {
            return None;
        }
        self.logged = Some(why.clone());
        self.logged.clone()
    }

    /// Puts the letters away for a press at `at` in `view`, and says whether it did: only while
    /// their card is on the screen, neither replaced by the reason of the engine nor left out of a
    /// view too small. A press in a window of its own (`apart`), whose places are its own, never does.
    fn press(&mut self, view: Rect, at: (f64, f64), apart: bool) -> bool {
        let on_screen =
            self.shown.is_none() && !self.paused && self.letters.shown() && self.card.is_some();
        let puts = on_screen && !apart && view.contains_exact(at);
        self.letters.away |= puts;
        puts
    }

    /// The rectangle it draws in.
    pub(super) fn reach(&self) -> Option<Rect> {
        self.card.map(|(card, _)| card)
    }

    /// Lays it in the middle of `view`, near its bottom, off `taken`; nowhere without a reason, or in
    /// a view it does not fit.
    fn lay(
        &mut self,
        (text, look): (&Text, &Look),
        view: Rect,
        taken: &[Rect],
        language: Language,
    ) {
        self.card = None;
        self.words.clear();
        match &self.shown {
            Some(why) => why.say(&mut self.words, language),
            None if self.paused => {
                self.words.push_str(Label::ProjectPausedHelp.text(language));
            }
            None if self.letters.shown() => self.words.push_str(&self.letters.words),
            None => return,
        }
        let width = look.tooltip_most.min(view.w);
        let size = self.notice(language).size((text, look), width);
        if size.0 <= view.w && size.1 <= view.h {
            let asked = (view.centred_x(size.0), view.bottom() - size.1);
            let (x, y) = MeasurePill::place(size, asked, view, taken);
            self.card = Some((Rect::new(x, y, size.0, size.1), width));
        }
    }

    /// What it says.
    fn notice(&self, language: Language) -> Notice<'_> {
        Notice {
            title: match self.shown {
                Some(_) => Label::EngineViewUndrawn.text(language),
                None if self.paused => Label::ProjectPausedElsewhere.text(language),
                None => self.letters.title(language),
            },
            words: &self.words,
        }
    }
}

impl Running {
    /// Follows why the engine does not draw the view, `by_engine` saying whether it is to: a reason
    /// that comes is written in the log, and the bars over the view are drawn again with it.
    pub(super) fn follow_view_notice(&mut self, by_engine: bool) {
        let now = crate::display::undrawn().filter(|_| by_engine);
        if !self.view_notice.follow(now, self.language) {
            return;
        }
        self.overlays_stale = true;
        let said = &mut self.session.editor.view_undrawn;
        said.clear();
        if let Some(why) = &self.view_notice.shown {
            why.say(said, self.language);
        }
        if let Some(undrawn) = self.view_notice.reason_to_log() {
            self.engine_view_undrawn(&undrawn);
        }
    }

    /// The view says that its project is `paused`, another window of the editor chosen since, or no
    /// longer.
    pub(super) fn say_paused(&mut self, paused: bool) {
        self.view_notice.paused = paused;
        self.overlays_stale = true;
    }

    /// Follows the letters no font has, met by any window: said over the view and once in the log.
    /// Costs a few reads while nothing changes.
    pub(super) fn follow_letters(&mut self) {
        let (changed, more) = self.view_notice.letters.follow(&self.text, self.language);
        if !changed {
            return;
        }
        let letters = &self.view_notice.letters;
        let said = &mut self.session.editor.letters_lacking;
        said.clone_from(&letters.words);
        if more {
            let title = letters.title(self.language);
            self.log.noted(
                [title, &letters.words, ""],
                (LogLevel::Warning, LogTopic::Document),
            );
        }
        self.overlays_stale = true;
        self.woken = true;
    }

    /// A press at `at` in the view puts the notice of the letters away: read, it hides no more of the
    /// scene. The log and `editor.state.get` keep it.
    pub(super) fn put_letters_away(&mut self, at: (f64, f64)) {
        let apart = self.apart.is_some();
        if self.view_notice.press(self.zones.view, at, apart) {
            self.overlays_stale = true;
            self.woken = true;
        }
    }

    /// Lays the notice over the view, off its bars and off `marks`, `inset` from its edges.
    pub(super) fn lay_view_notice(&mut self, marks: &[Rect], inset: i64) {
        let look = &self.inputs.look;
        let notice = &self.view_notice;
        let taken: Vec<Rect> = if notice.shown.is_some() || notice.paused || notice.letters.shown()
        {
            let bars = self.tools.reaches(look);
            bars.chain(marks.iter().copied()).collect()
        } else {
            Vec::new()
        };
        let view = self.zones.view.inset(inset);
        self.view_notice
            .lay((&self.text, look), view, &taken, self.language);
    }

    /// Draws the notice where it was laid.
    pub(super) fn draw_view_notice(&mut self) {
        if let Some((card, width)) = self.view_notice.card {
            self.view_notice.notice(self.language).draw(
                &mut self.frame,
                (&self.text, &self.inputs.look),
                card,
                width,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_controls::widgets::test_kit::{look, text};

    use super::*;

    /// A view the engine was refused says why, over itself, until it is drawn; and the log once. Fault
    /// seen failing: the reason on the stream of errors alone, the view mute.
    #[test]
    fn a_view_refused_says_why_until_it_is_drawn() {
        let (text, look) = (text(1.0), look(1.0));
        let view = Rect::new(100, 50, 800, 600);
        let mut notice = ViewNotice::default();
        let french = Language::French;
        assert!(!notice.follow(None, french), "nothing wrong");
        let why = Arc::new(Undrawn::refused("every place is taken"));
        assert!(notice.follow(Some(Arc::clone(&why)), french));
        assert!(!notice.follow(Some(Arc::clone(&why)), french), "said");
        // A program reads it in the language of the window, as the view shows it.
        assert!(notice.follow(Some(Arc::clone(&why)), Language::English));
        assert_eq!(notice.reason_to_log().as_ref(), Some(&*why));
        let bar = Rect::new(400, 500, 200, 150);
        for language in Language::ALL {
            notice.lay((&text, &look), view, &[bar], language);
            let words = notice.notice(language).words;
            assert!(words.contains("every place is taken"), "{words}");
            assert!(words.contains(Label::EngineAskedAgain.text(language)));
            let card = notice.reach().unwrap_or_default();
            assert!(card.w > 0 && card.cut_to(view) == Some(card), "in the view");
            assert!(!card.overlaps(&bar), "off the bars");
        }
        // Another document in front, then the scene again: the log keeps one line.
        assert!(notice.follow(None, french));
        assert!(notice.follow(Some(why), french));
        assert_eq!(notice.reason_to_log(), None);
        assert!(notice.follow(None, french));
        notice.lay((&text, &look), view, &[], Language::French);
        assert_eq!(notice.reach(), None, "drawn again");
    }

    /// A project paused says so over its last image, in the language of the window. Fault posed: the
    /// letters lacking said in its place → a window that does not answer, without a word.
    #[test]
    fn a_project_paused_for_another_says_it_over_its_last_image() {
        let (text, look) = (text(1.0), look(1.0));
        let view = Rect::new(100, 50, 800, 600);
        let mut notice = ViewNotice {
            paused: true,
            ..ViewNotice::default()
        };
        for language in Language::ALL {
            notice.lay((&text, &look), view, &[], language);
            let said = notice.notice(language);
            assert_eq!(said.title, Label::ProjectPausedElsewhere.text(language));
            assert_eq!(said.words, Label::ProjectPausedHelp.text(language));
            assert!(notice.reach().is_some());
        }
        notice.paused = false;
        notice.lay((&text, &look), view, &[], Language::French);
        assert_eq!(notice.reach(), None);
    }

    /// A letter no font has is said over the view in words the person can read, until she presses
    /// there; to a program as long as it lacks. Fault seen failing: the stream of errors alone.
    #[test]
    fn the_letters_no_font_has_are_said_until_a_press() {
        let (text, look) = (text(1.0), look(1.0));
        let view = Rect::new(100, 50, 800, 600);
        let mut notice = ViewNotice::default();
        assert_eq!(
            notice.letters.follow(&text, Language::French),
            (false, false)
        );
        notice.lay((&text, &look), view, &[], Language::French);
        assert_eq!(notice.reach(), None);
        // A letter of private use: no font of a system has it.
        text.width(Style::Row, "\u{10FFFF}");
        assert_eq!(notice.letters.follow(&text, Language::French), (true, true));
        assert_eq!(
            notice.letters.follow(&text, Language::French),
            (false, false)
        );
        notice.lay((&text, &look), view, &[], Language::French);
        let said = notice.notice(Language::French);
        assert_eq!(said.title, notice.letters.title(Language::French));
        assert!(said.words.contains("U+10FFFF"), "{}", said.words);
        assert!(notice.reach().is_some());
        let at = (200.0, 100.0);
        assert!(!notice.press(view, (0.0, 0.0), false), "beside it");
        assert!(!notice.press(view, at, true), "in another window");
        // Nobody read it: the reason of the engine in its place, or a view too small for it.
        let why = Arc::new(Undrawn::refused("every place is taken"));
        notice.shown = Some(why);
        notice.lay((&text, &look), view, &[], Language::French);
        assert!(!notice.press(view, at, false), "another reason shows");
        notice.shown = None;
        let small = Rect::new(100, 50, 200, 60);
        notice.lay((&text, &look), small, &[], Language::French);
        assert!(!notice.press(small, at, false), "no room for it");
        assert!(notice.letters.shown());
        notice.lay((&text, &look), view, &[], Language::French);
        assert!(notice.press(view, at, false));
        notice.lay((&text, &look), view, &[], Language::French);
        assert_eq!(notice.reach(), None);
        assert!(!notice.letters.words.is_empty(), "a program still reads it");
    }

    /// The words follow the language of the window; a writing said is not said again when the fonts
    /// asked change and it lacks still, and a notice put away stays so. Faults seen failing: the
    /// words left in the language before; the log written, and the notice back, at each change.
    #[test]
    fn the_letters_no_font_has_are_said_once_in_the_language_of_the_window() {
        let mut text = text(1.0);
        let mut letters = Letters::default();
        text.width(Style::Row, "\u{10FFFF}");
        assert_eq!(letters.follow(&text, Language::French), (true, true));
        let help = |language| Label::LettersLackingHelp.text(language);
        assert!(letters.words.ends_with(help(Language::French)));
        assert_eq!(letters.follow(&text, Language::Spanish), (true, false));
        assert!(letters.words.ends_with(help(Language::Spanish)));
        assert_eq!(letters.follow(&text, Language::Spanish), (false, false));
        // The forms of the ideographs change: the fonts are asked again.
        for (language, away) in [(Language::Japanese, false), (Language::French, true)] {
            letters.away = away;
            assert!(text.set_language(language.code()));
            assert_eq!(letters.follow(&text, language), (true, false));
            assert!(!letters.shown() && letters.words.is_empty());
            text.width(Style::Row, "\u{10FFFF}");
            assert_eq!(letters.follow(&text, language), (true, false), "said");
            assert_eq!(letters.shown(), !away);
        }
    }
}
