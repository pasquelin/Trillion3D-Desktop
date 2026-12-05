//! The bar of a journal, in the line of title of its panel: on one line, its menus of filters
//! (one by family: how grave a line is, what it is about), each a button of a glyph that writes
//! what it keeps (« Niveau : Tout »), then the search. The button that clears the journal is a
//! tool of the head, after the bar. When the room is short the menus and the search give way
//! together, each by its share of its width, the search no narrower than its least; the menus cut
//! their words with an ellipsis.
//!
//! A menu of filters lists « Tout » then the values of its family, each ticked when kept; several
//! can be ticked. None ticked keeps them all, and « Tout » is ticked then: it clears the family.

use super::menu::{Level, Lines};
use super::surface::Surface;
use super::{Event, FieldKind, Intent, Look, MenuButton, MenuEntry, MenuItem, Rect, TextField};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::HALVES;
use crate::text::Text;

/// Fixed (structure): the families of filters of a journal: its levels, its subjects.
pub const FACETS: usize = 2;

/// The bit of the value at `place` in the choice of a family: the values kept are the bits set,
/// none set keeps them all.
pub fn bit(place: usize) -> u32 {
    u32::try_from(place)
        .ok()
        .and_then(|place| 1_u32.checked_shl(place))
        .unwrap_or_default()
}

/// A family of filters: its name, its values (their words, and their glyph if they have one), the
/// values kept.
#[derive(Clone, Copy, Debug)]
pub struct Facet<'a> {
    /// Its name.
    pub name: &'a str,
    /// Its values: their words, and their glyph if they have one.
    pub values: &'a [(&'a str, Option<Icon>)],
    /// The values kept, one bit each.
    pub chosen: u32,
}

/// The words of a bar, from the table of labels.
#[derive(Clone, Copy, Debug)]
pub struct LogWords<'a> {
    /// What the search finds, shown while it is empty.
    pub search: &'a str,
    /// Every value of a family: the first line of its menu, and what its button writes then.
    pub all: &'a str,
    /// What a button writes: its family, then what it keeps (`{}` for each).
    pub summary: &'a str,
    /// Between two values kept but the last two, and before the last one.
    pub comma: &'a str,
    /// Before the last value kept.
    pub or: &'a str,
}

/// What a bar means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogIntent {
    /// Nothing to do.
    None,
    /// The search changed: read it with [`LogBar::query`].
    Searched,
    /// The family at the index keeps these values now.
    Filtered(usize, u32),
}

/// Where the parts of a bar lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogParts {
    /// The buttons of the menus, by family.
    pub menus: [Rect; FACETS],
    pub search: Rect,
}

/// The lines of the menu of a family.
struct FacetLines<'a> {
    facet: &'a Facet<'a>,
    all: &'a str,
}

impl Lines for FacetLines<'_> {
    fn count(&self) -> usize {
        self.facet.values.len() + 1
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let Some(place) = index.checked_sub(1) else {
            return MenuEntry::Item(MenuItem {
                tick: Some(self.facet.chosen == 0),
                ..MenuItem::new(self.all)
            });
        };
        let (words, icon) = self.facet.values.get(place).copied().unwrap_or(("", None));
        MenuEntry::Item(MenuItem {
            tick: Some(self.facet.chosen & bit(place) != 0),
            icon: icon.map(|icon| (icon, None)),
            ..MenuItem::new(words)
        })
    }
}

impl FacetLines<'_> {
    /// What the family keeps once the line `index` is chosen: « Tout » clears it, a value is
    /// turned.
    fn chosen(&self, index: usize) -> u32 {
        index
            .checked_sub(1)
            .map_or(0, |place| self.facet.chosen ^ bit(place))
    }
}

/// The state of the bar of a journal, kept by the caller.
#[derive(Clone, Debug)]
pub struct LogBar {
    /// The search.
    search: TextField,
    /// The menus, by family.
    menus: [MenuButton; FACETS],
    /// What each button writes, written again when what it keeps changes.
    summaries: [String; FACETS],
}

/// What is seen of a bar besides what it shows: its search, its menus.
type LogFace = (
    (bool, bool, bool, (usize, usize, usize)),
    [MenuButton; FACETS],
);

/// Fixed (structure): the room of what a button writes, in bytes, reserved when the bar is made
/// so that writing it allocates nothing (a longer summary grows its room once).
const SUMMARY_BYTES: usize = 160;

impl LogBar {
    /// A bar whose search holds `capacity` bytes. Off the images.
    pub fn new(capacity: usize) -> Self {
        Self {
            search: TextField::new(FieldKind::Search, "", capacity),
            menus: [MenuButton::default(); FACETS],
            summaries: std::array::from_fn(|_| String::with_capacity(SUMMARY_BYTES)),
        }
    }

    /// The words searched.
    pub fn query(&self) -> &str {
        self.search.text()
    }

    /// Empties the search.
    pub fn clear_search(&mut self) {
        self.search.set("");
    }

    /// What the button of `facet` writes: its family, then « Tout », or what it keeps, the last
    /// two parted by `or` (a line kept is of any of them).
    fn summarise(out: &mut String, facet: &Facet<'_>, words: &LogWords<'_>) {
        out.clear();
        let mut holes = words.summary.split("{}");
        out.push_str(holes.next().unwrap_or_default());
        out.push_str(facet.name);
        out.push_str(holes.next().unwrap_or_default());
        let kept = || {
            facet
                .values
                .iter()
                .enumerate()
                .filter(|(place, _)| facet.chosen & bit(*place) != 0)
                .map(|(_, (value, _))| *value)
        };
        let last = kept().count().saturating_sub(1);
        if last == 0 && kept().next().is_none() {
            out.push_str(words.all);
        }
        for (rank, value) in kept().enumerate() {
            if rank > 0 {
                out.push_str(if rank == last { words.or } else { words.comma });
            }
            out.push_str(value);
        }
        for rest in holes {
            out.push_str(rest);
        }
    }

    /// Writes again what each button writes, for `facets`.
    fn refresh(&mut self, facets: &[Facet<'_>; FACETS], words: &LogWords<'_>) {
        for (out, facet) in self.summaries.iter_mut().zip(facets) {
            Self::summarise(out, facet, words);
        }
    }

    /// Where the parts of the bar at `rect` lie, its buttons writing `summaries`: each at its
    /// width, then the search at the width of the style; when the room is short, each gives way
    /// by its share of its width, the search no narrower than its least.
    fn lay(text: &Text, look: &Look, rect: Rect, summaries: &[String; FACETS]) -> LogParts {
        let side = look.control;
        let gap = look.gap;
        let (wide, least) = look.header_search;
        let y = rect.y + (rect.h - side) / HALVES;
        let room = (rect.w - FACETS as i64 * gap).max(0);
        let natural: [i64; FACETS] =
            std::array::from_fn(|index| MenuButton::labelled_width(text, look, &summaries[index]));
        let buttons: i64 = natural.iter().sum();
        let (widths, search) = if buttons + wide <= room {
            (natural, wide)
        } else {
            // Each gives way by its share of what the three ask (rounded up: never a pixel past
            // the room); the search takes what the menus leave.
            let share = |over: i64, width: i64, of: i64| {
                let of = of.max(1);
                (over * width + of - 1) / of
            };
            let over = buttons + wide - room;
            let widths = natural.map(|width| width - share(over, width, buttons + wide));
            let search = room - widths.iter().sum::<i64>();
            if search >= least {
                (widths, search)
            } else {
                // The search holds at its least; the menus give the rest.
                let over = buttons + least - room;
                let widths = natural.map(|width| (width - share(over, width, buttons)).max(0));
                (widths, least.min(room))
            }
        };
        let mut x = rect.x;
        let menus = widths.map(|width| {
            let at = Rect::new(x, y, width, side);
            x += width + gap;
            at
        });
        LogParts {
            menus,
            search: Rect::new(x, y, search.max(0), side),
        }
    }

    /// Where the parts of the bar at `rect` lie, for `facets` with `words`.
    pub fn parts(
        &mut self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
    ) -> LogParts {
        self.refresh(facets, words);
        Self::lay(text, look, rect, &self.summaries)
    }

    /// What the pointer looks like over `point` of the bar at `rect`: over the search, what its
    /// field says; the hand over a button of a menu; the arrow elsewhere.
    pub fn cursor_at(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        point: (f32, f32),
    ) -> super::Cursor {
        let parts = Self::lay(text, look, rect, &self.summaries);
        if parts.search.contains(point) {
            self.search.cursor()
        } else if parts.menus.iter().any(|menu| menu.contains(point)) {
            super::Cursor::Pointer
        } else {
            super::Cursor::Default
        }
    }

    /// The button of a menu under `point` of the bar at `rect`, and what it writes: its bubble of
    /// help names it so, and says how its menu keeps its values.
    pub fn tip_at(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        point: (f32, f32),
    ) -> Option<(Rect, &str)> {
        let parts = Self::lay(text, look, rect, &self.summaries);
        parts
            .menus
            .iter()
            .zip(&self.summaries)
            .find(|(menu, _)| menu.contains(point))
            .map(|(menu, words)| (*menu, words.as_str()))
    }

    /// What is seen of the bar: two equal faces draw the same.
    fn face(&self) -> LogFace {
        (self.search.face(), self.menus)
    }

    /// Takes `event` of the window the bar at `rect` is in, its menus in surfaces of their own;
    /// and says whether what the bar shows changed (a hover, a press, the caret, a menu).
    pub fn event_seen(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
    ) -> (LogIntent, bool) {
        let before = self.face();
        let parts = self.parts((text, look), rect, (facets, words));
        let intent = self.event_bar(event, (text, look), &parts, (facets, words));
        (intent, intent != LogIntent::None || self.face() != before)
    }

    /// Takes `event` for the bar whose parts are `parts`.
    fn event_bar(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        parts: &LogParts,
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
    ) -> LogIntent {
        for (index, (menu, facet)) in self.menus.iter_mut().zip(facets).enumerate() {
            if !(menu.is_open() || event.is_pointer()) {
                continue;
            }
            let lines = FacetLines {
                facet,
                all: words.all,
            };
            match menu.event_hover(event, parts.menus[index], &lines, look.menu_grace) {
                Intent::Chosen(line) => return LogIntent::Filtered(index, lines.chosen(line)),
                Intent::None => {}
                _ => return LogIntent::None,
            }
            // A menu asked keeps what it takes; the pointer moves on to the other parts.
            if menu.asked() && !matches!(event, Event::Move(..)) {
                return LogIntent::None;
            }
        }
        match self.search.event(event, parts.search, look, text) {
            Intent::Edited | Intent::Reverted => LogIntent::Searched,
            _ => LogIntent::None,
        }
    }

    /// Draws the bar at `rect` for `facets` with `words`: its menus, its search.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
    ) {
        let parts = self.parts((text, look), rect, (facets, words));
        for ((menu, summary), (at, facet)) in self
            .menus
            .iter()
            .zip(&self.summaries)
            .zip(parts.menus.iter().zip(facets))
        {
            if at.w > 0 {
                menu.draw_labelled(
                    canvas,
                    (text, look),
                    (Icon::Filter, *at),
                    (summary, facet.chosen != 0),
                );
            }
        }
        self.search
            .draw(canvas, text, look, parts.search, words.search);
    }

    /// Its menus: what the window gives the clock to, and the pointer over their surface.
    pub fn menus_mut(&mut self) -> std::slice::IterMut<'_, MenuButton> {
        self.menus.iter_mut()
    }

    /// The menu open, if one is: its family.
    fn open(&self) -> Option<usize> {
        self.menus.iter().position(MenuButton::is_open)
    }

    /// What its open menu opens over the content, if one is open.
    pub fn surface(
        &self,
        (text, look): (&Text, &Look),
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
    ) -> Option<Surface> {
        let index = self.open()?;
        let lines = FacetLines {
            facet: facets.get(index)?,
            all: words.all,
        };
        self.menus[index].surface((Level::List, Rect::default()), (text, look), &lines)
    }

    /// What the pointer looks like at `point` of the surface of its open menu, `size` large.
    pub fn surface_cursor(
        &self,
        look: &Look,
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
        at: ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        let Some((index, facet)) = self
            .open()
            .and_then(|index| Some((index, facets.get(index)?)))
        else {
            return super::Cursor::Default;
        };
        let lines = FacetLines {
            facet,
            all: words.all,
        };
        self.menus[index].surface_cursor((Level::List, look), &lines, at)
    }

    /// Takes `event`, in the pixels of the surface of its open menu (`size` large).
    pub fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
        size: (i64, i64),
    ) -> LogIntent {
        let Some(index) = self.open() else {
            return LogIntent::None;
        };
        let Some(facet) = facets.get(index) else {
            return LogIntent::None;
        };
        let lines = FacetLines {
            facet,
            all: words.all,
        };
        match self.menus[index].event_surface((Level::List, event), look, &lines, size) {
            Intent::Chosen(line) => LogIntent::Filtered(index, lines.chosen(line)),
            _ => LogIntent::None,
        }
    }

    /// Draws its open menu at (0, 0) of the canvas of its surface, `size` large.
    pub fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (facets, words): (&[Facet<'_>; FACETS], &LogWords<'_>),
        size: (i64, i64),
    ) {
        let Some(index) = self.open() else {
            return;
        };
        let Some(facet) = facets.get(index) else {
            return;
        };
        let lines = FacetLines {
            facet,
            all: words.all,
        };
        self.menus[index].draw_surface((Level::List, canvas), (text, look), &lines, size);
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::text;
    use super::*;

    const LEVELS: [(&str, Option<Icon>); 3] = [
        ("Information", Some(Icon::Done)),
        ("Avertissement", Some(Icon::Warning)),
        ("Échec", Some(Icon::Alert)),
    ];

    const WORDS: LogWords<'static> = LogWords {
        search: "Rechercher...",
        all: "Tout",
        summary: "{} : {}",
        comma: ", ",
        or: " ou ",
    };

    fn levels(chosen: u32) -> Facet<'static> {
        Facet {
            name: "Niveau",
            values: &LEVELS,
            chosen,
        }
    }

    fn summary(chosen: u32) -> String {
        let mut out = String::new();
        LogBar::summarise(&mut out, &levels(chosen), &WORDS);
        out
    }

    #[test]
    fn a_menu_of_filters_opens_as_the_pointer_comes_over_its_button_and_a_click_asks_it() {
        use super::super::test_kit::{NONE, click};
        let (text, look) = (
            text(1.0),
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
        );
        let facets = [levels(0), levels(0)];
        let rect = Rect::new(10, 0, 1000, 40);
        let mut bar = LogBar::new(64);
        let parts = bar.parts((&text, &look), rect, (&facets, &WORDS));
        let play = |bar: &mut LogBar, event| {
            bar.event_seen(event, (&text, &look), rect, (&facets, &WORDS))
        };
        let opened = |bar: &LogBar| {
            bar.surface((&text, &look), (&facets, &WORDS))
                .map(|surface| surface.anchor)
        };
        play(&mut bar, Event::Move(Rect::middle(parts.menus[1]), NONE));
        assert_eq!(
            opened(&bar),
            Some(parts.menus[1]),
            "the menu of the button under the pointer, with no click"
        );
        assert!(bar.menus.iter().all(|menu| !menu.asked()));
        // Crossed by the pointer, it leaves the keys to the search.
        for event in click(Rect::middle(parts.search)) {
            play(&mut bar, event);
        }
        assert_eq!(opened(&bar), None, "a press away closes it");
        play(&mut bar, Event::Move(Rect::middle(parts.menus[0]), NONE));
        for event in click(Rect::middle(parts.menus[0])) {
            play(&mut bar, event);
        }
        assert_eq!(opened(&bar), Some(parts.menus[0]));
        assert!(bar.menus[0].asked(), "a click asks it and keeps it open");
    }

    #[test]
    fn a_menu_of_filters_writes_its_family_then_all_or_what_it_keeps_the_last_two_parted_by_or() {
        assert_eq!(summary(0), "Niveau : Tout");
        assert_eq!(summary(0b010), "Niveau : Avertissement");
        assert_eq!(summary(0b110), "Niveau : Avertissement ou Échec");
        assert_eq!(
            summary(0b111),
            "Niveau : Information, Avertissement ou Échec"
        );
    }

    #[test]
    fn all_is_ticked_when_nothing_is_kept_and_clears_the_family_a_value_turns_alone() {
        let none = levels(0);
        let lines = FacetLines {
            facet: &none,
            all: "Tout",
        };
        assert_eq!(lines.count(), 4);
        let tick = |lines: &FacetLines<'_>, index| match lines.entry(index) {
            MenuEntry::Item(item) => (item.tick, item.icon.is_some()),
            _ => (None, false),
        };
        assert_eq!(tick(&lines, 0), (Some(true), false), "« Tout », no glyph");
        assert_eq!(tick(&lines, 2), (Some(false), true), "a level, its glyph");
        assert_eq!(lines.chosen(2), 0b010, "the warnings alone");
        let warnings = levels(0b010);
        let lines = FacetLines {
            facet: &warnings,
            all: "Tout",
        };
        assert_eq!(tick(&lines, 0), (Some(false), false));
        assert_eq!(tick(&lines, 2), (Some(true), true));
        assert_eq!(lines.chosen(3), 0b110, "several kept at once");
        assert_eq!(lines.chosen(2), 0, "the last one dropped: all again");
        assert_eq!(lines.chosen(0), 0, "« Tout » clears the family");
    }

    #[test]
    fn the_menus_and_the_search_give_way_together_the_search_never_narrower_than_its_least() {
        let text = text(1.0);
        let look = Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        );
        let (wide, least) = look.header_search;
        let summaries = [summary(0), "Sujet : Tout".to_owned()];
        let natural = summaries
            .clone()
            .map(|words| MenuButton::labelled_width(&text, &look, &words));
        let lay = |width| LogBar::lay(&text, &look, Rect::new(10, 0, width, 40), &summaries);
        let check = |parts: &LogParts, width: i64| {
            let mut x = 10;
            for menu in parts.menus.iter().chain([&parts.search]) {
                assert!(menu.x >= x && menu.w >= 0, "{parts:?}");
                x = menu.right();
            }
            assert!(x <= 10 + width, "nothing past the end: {parts:?}");
        };
        // Room enough: each at its width, the search at the style's.
        let roomy = lay(1000);
        check(&roomy, 1000);
        assert_eq!(roomy.menus.map(|menu| menu.w), natural);
        assert_eq!(roomy.search.w, wide);
        assert_eq!(roomy.menus[1].x, roomy.menus[0].right() + look.gap);
        // Short: all three narrower, by their shares.
        let short = natural[0] + natural[1] + wide + 2 * look.gap - 60;
        let parts = lay(short);
        check(&parts, short);
        assert!(parts.search.w < wide && parts.search.w > least, "{parts:?}");
        assert!(parts.menus[0].w < natural[0] && parts.menus[1].w < natural[1]);
        // Shorter: the search holds at its least, the menus give the rest.
        let shorter = least + 2 * look.gap + 40;
        let parts = lay(shorter);
        check(&parts, shorter);
        assert_eq!(parts.search.w, least);
        assert!(parts.menus.iter().all(|menu| menu.w <= 40));
    }

    #[test]
    fn each_button_of_a_filter_names_its_bubble_with_what_it_writes_and_the_search_has_none() {
        let text = text(1.0);
        let look = Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        );
        let subjects = Facet {
            name: "Sujet",
            values: &LEVELS,
            chosen: 0,
        };
        let mut bar = LogBar::new(64);
        let rect = Rect::new(10, 0, 1000, 40);
        let parts = bar.parts((&text, &look), rect, (&[levels(0b010), subjects], &WORDS));
        let first = bar.tip_at((&text, &look), rect, parts.menus[0].middle());
        assert_eq!(first, Some((parts.menus[0], "Niveau : Avertissement")));
        let second = bar.tip_at((&text, &look), rect, parts.menus[1].middle());
        assert_eq!(second, Some((parts.menus[1], "Sujet : Tout")));
        assert_eq!(
            bar.tip_at((&text, &look), rect, parts.search.middle()),
            None
        );
    }
}
