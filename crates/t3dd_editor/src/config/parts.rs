//! The parts of the window of settings that are played, in the order Tab walks them: the search and
//! the list of pages, the choices of where the values go, the heads of the sections and what each
//! line holds (its control, every part of it, its button that puts the value back, the one of what
//! is said under it), the buttons of the foot. The keys, a command that reads the window and one
//! that presses a part of it go by this one list.

use std::fmt::Write as _;

use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    self, ActionLine, Event, FootRole, Key, Look, Mods, SliderField, Small, StopId, StopRole,
    Toggle, WindowFrame, WindowStop,
};

use super::{
    Config, ConfigIntent, Control, Focus, Item, TARGETS, choose_option, control_lines,
    foot_buttons, measured_field, note_words, show_value, slider_parts, slot_rects,
};
use crate::command;
use crate::labels::Label;
use crate::panels::write_colour;
use crate::sample_data::Value;
use crate::session::Session;
use crate::ui::Rect;
use crate::window_said::WindowSaid;

/// Fixed (structure): the groups of the parts of the window: its column, the choices of where the
/// values go, the heads of its sections, the button of the warning of a shortcut held; past them,
/// a group a line.
const COLUMN: usize = 0;
/// Fixed (structure): see [`COLUMN`].
const TARGET: usize = 1;
/// Fixed (structure): see [`COLUMN`].
const SECTION: usize = 2;
/// Fixed (structure): see [`COLUMN`].
const CONFLICT: usize = 3;
/// Fixed (structure): see [`COLUMN`].
const ROWS: usize = 4;

/// The search.
pub(super) const SEARCH: StopId = StopId::new(COLUMN, 0);
/// The list of the pages.
pub(super) const PAGES: StopId = StopId::new(COLUMN, 1);

/// The line of the part `id`, if a line has it.
pub(super) fn row_of(id: StopId) -> Option<usize> {
    if id.group == StopId::FOOT {
        return None;
    }
    id.group.checked_sub(ROWS)
}

/// Whether the part `id` lies on the page, and goes with it.
pub(super) fn on_page(id: StopId) -> bool {
    id.group >= SECTION && id.group != StopId::FOOT
}

impl Config {
    /// Lists the parts of the window that are played now ([`Self::stops`]), in the storage they
    /// have: the whole page, scrolled out of view or not.
    pub(super) fn list_stops(&mut self, setup: (&Text, &Look)) {
        // Apply plays once a value waits.
        self.frame.set_waiting(FootRole::Apply, !self.pending());
        let mut stops = std::mem::take(&mut self.stops);
        stops.clear();
        self.add_stops(setup, &mut stops);
        self.stops = stops;
    }

    /// Adds those parts to `stops`.
    fn add_stops(&self, setup: (&Text, &Look), stops: &mut Vec<WindowStop>) {
        let (_, look) = setup;
        let layout = &self.layout;
        let around = |id: StopId, role: StopRole, rect: Rect| WindowStop {
            id,
            role,
            rect,
            enabled: true,
            scrolls: false,
        };
        stops.push(around(SEARCH, StopRole::Field, layout.top));
        stops.push(around(PAGES, StopRole::List, layout.list));
        for (rank, rect) in layout.actions.iter().enumerate() {
            if rect.w > 0 {
                stops.push(around(StopId::new(TARGET, rank), StopRole::Button, *rect));
            }
        }
        let view = layout.content;
        let width = self.line_width(look);
        let mut y = view.y - self.scroll.offset;
        for (item, height) in self.items.iter().zip(&self.heights) {
            let rect = Rect::new(view.x, y, width, *height);
            y += height;
            match *item {
                Item::Section(index) => stops.push(WindowStop {
                    scrolls: true,
                    ..around(StopId::new(SECTION, index), StopRole::Section, rect)
                }),
                Item::Row(index) => self.add_row_stops(index, rect, setup, stops),
                Item::Conflict => {
                    if let Some(button) = self.conflict_button_at(rect, setup) {
                        stops.push(WindowStop {
                            scrolls: true,
                            ..around(StopId::new(CONFLICT, 0), StopRole::Button, button)
                        });
                    }
                }
                Item::Empty => {}
            }
        }
        self.frame.foot_stops(layout, stops);
    }

    /// Adds the parts of the line `index` at `rect` to `stops`: those of its control, its button
    /// that puts the value back, the one of what is said under it.
    fn add_row_stops(
        &self,
        index: usize,
        rect: Rect,
        (text, look): (&Text, &Look),
        stops: &mut Vec<WindowStop>,
    ) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let settable = row.settable();
        let mut add = |item: usize, role: StopRole, rect: Rect, enabled: bool| {
            stops.push(WindowStop {
                id: StopId::new(ROWS + index, item),
                role,
                rect,
                enabled,
                scrolls: true,
            });
        };
        let control = self.own_control(index, rect);
        match &row.control {
            Control::Toggle(..) => {
                let switch = Toggle::at_end(look, control, 0);
                add(0, StopRole::Switch, switch, settable);
            }
            Control::Choice(..) => add(0, StopRole::Choice, control, settable),
            Control::Number(..) | Control::Text(_) => {
                add(0, StopRole::Field, control, settable);
            }
            Control::SliderField(..) => {
                let (_, field) = SliderField::parts(look, control, measured_field(row, look));
                add(0, StopRole::Field, field, settable);
            }
            Control::Slider(..) => {
                add(0, StopRole::Slider, slider_parts(control, look).0, settable);
            }
            Control::Color(_) => {
                let swatch = control.square_at_start(control.h);
                add(0, StopRole::Swatch, swatch, settable);
            }
            Control::Shaped(shaped) => shaped.field.stops(control, look, &mut add),
            Control::Action(..) => add(0, StopRole::Button, control, settable),
            Control::Capture(_) => {
                for (slot, rect) in slot_rects(control, look).into_iter().enumerate() {
                    add(slot, StopRole::Button, rect, settable);
                }
            }
            Control::Readout(_) | Control::None => {}
        }
        let line = self.line_at(index, rect);
        if let Some(differs) = row.reset_differs() {
            add(StopId::RESET, StopRole::Button, line.reset, differs);
        }
        if let Some((words, action, warns)) = row.said.note()
            && !action.is_empty()
        {
            let said = note_words(words, action, warns, look);
            let (button, _) = ActionLine::button_at(text, look, line.note, said.action);
            add(StopId::NOTE, StopRole::Button, button, true);
        }
    }

    /// The part typed in, if one is.
    fn typed_stop(&self) -> Option<StopId> {
        Some(match self.focus? {
            Focus::Search => SEARCH,
            Focus::Row(index) => {
                let part = match self.rows.get(index).map(|row| &row.control) {
                    Some(Control::Shaped(shaped)) => shaped.field.edited_part()?,
                    _ => 0,
                };
                StopId::new(ROWS + index, part)
            }
        })
    }

    /// Tab: the keys go to the next part (`backward`, the one before), a field left validated as a
    /// press away validates it (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.5).
    pub(super) fn walk(&mut self, backward: bool, setup: (&Text, &Look)) {
        let (text, look) = setup;
        let from = self.typed_stop().or(self.frame.at());
        let lines = self.lines_of(from);
        self.lose_focus(text, look);
        self.list_stops(setup);
        // A line of a list left empty is gone: the one after it has its number now.
        let moved_up = !backward && self.lines_of(from) < lines;
        let next = from
            .filter(|id| moved_up && self.stops.iter().any(|stop| stop.id == *id))
            .or_else(|| WindowFrame::next(&self.stops, from, backward));
        if let Some(next) = next {
            self.land(next, setup);
        }
    }

    /// The lines of the list the part `id` belongs to.
    fn lines_of(&self, id: Option<StopId>) -> usize {
        match id.and_then(row_of).and_then(|index| self.rows.get(index)) {
            Some(row) => control_lines(&row.control),
            None => 0,
        }
    }

    /// The keys come to the part `id`, scrolled into the view, its line asked by its name: a field is
    /// not typed in yet, so that it follows what is written elsewhere.
    pub(super) fn come_to(&mut self, id: StopId, setup: (&Text, &Look)) {
        self.frame.go_to(id);
        self.reveal_stop(id, setup);
        if self
            .stop(id)
            .is_some_and(|stop| stop.role == StopRole::Field)
        {
            self.focus = row_of(id).map(Focus::Row);
        }
    }

    /// The keys go to the part `id`, scrolled into the view; one typed in begins to be, all its
    /// text selected.
    pub(super) fn land(&mut self, id: StopId, setup: (&Text, &Look)) {
        self.frame.go_to(id);
        self.reveal_stop(id, setup);
        let field = |stop: &WindowStop| stop.id == id && stop.role == StopRole::Field;
        if !self.stops.iter().any(field) {
            return;
        }
        let look = setup.1;
        let Some(index) = row_of(id) else {
            self.search.start_selected();
            self.focus = Some(Focus::Search);
            return;
        };
        match self.rows.get_mut(index).map(|row| &mut row.control) {
            Some(Control::Text(field)) => field.start_selected(),
            Some(Control::Number(field, spec)) => field.start_typing(spec, look),
            Some(Control::SliderField(pair, spec)) => pair.field.start_typing(spec, look),
            Some(Control::Shaped(shaped)) => shaped.field.start_part(id.item, look),
            _ => return,
        }
        self.focus = Some(Focus::Row(index));
    }

    /// Scrolls the view the least for the part `id` to show whole, its line first; the parts are
    /// listed again where they lie then.
    fn reveal_stop(&mut self, id: StopId, setup: (&Text, &Look)) {
        let look = setup.1;
        let shown = match (row_of(id), id.group) {
            (Some(index), _) => Item::Row(index),
            (None, SECTION) => Item::Section(id.item),
            (None, CONFLICT) => Item::Conflict,
            _ => return,
        };
        self.show_whole(shown, look);
        self.list_stops(setup);
        let Some(rect) = self.stop(id).map(|stop| stop.rect) else {
            return;
        };
        let view = self.layout.content;
        if !(rect.y >= view.y && rect.bottom() <= view.bottom()) {
            let offset = self.scroll.offset;
            let top = rect.y - view.y + offset;
            self.scroll_to(widgets::revealed((top, rect.h), offset, view.h));
            self.place(look);
            self.list_stops(setup);
        }
    }

    /// The part `id`, where it lies as last listed.
    fn stop(&self, id: StopId) -> Option<&WindowStop> {
        self.stops.iter().find(|stop| stop.id == id)
    }

    /// The first part of the line `index` that is played: where the keys go when the line is
    /// opened by its name.
    pub(super) fn first_stop(&mut self, index: usize, setup: (&Text, &Look)) -> Option<StopId> {
        self.list_stops(setup);
        let of_line = |stop: &&WindowStop| row_of(stop.id) == Some(index) && stop.enabled;
        self.stops.iter().find(of_line).map(|stop| stop.id)
    }

    /// The line whose control takes the arrows, the keys being on it: a list of choices, a rail.
    pub(super) fn arrows_line(&self) -> Option<usize> {
        let id = self.frame.at()?;
        let stop = self.stop(id)?;
        row_of(id).filter(|_| stop.role.takes_arrows() && stop.enabled)
    }

    /// Whether the keys are on a part that leaves the arrows without use: they move no page then.
    pub(super) fn arrows_idle(&self) -> bool {
        self.frame.shown_at().is_some_and(|id| id != PAGES)
    }

    /// Presses the part `id` as the pointer would, in its middle, brought into the view: what the
    /// editor is to do. The keys stay on it.
    pub(super) fn press_stop(
        &mut self,
        id: StopId,
        setup: (&Text, &Look),
        session: &Session,
    ) -> ConfigIntent {
        self.reveal_stop(id, setup);
        let Some(stop) = self.stop(id).filter(|stop| stop.enabled).copied() else {
            return ConfigIntent::None;
        };
        let view = self.layout.content;
        let (top, bottom) = if stop.scrolls {
            (
                stop.rect.y.max(view.y),
                stop.rect.bottom().min(view.bottom()),
            )
        } else {
            (stop.rect.y, stop.rect.bottom())
        };
        let seen = Rect {
            y: top,
            h: (bottom - top).max(0),
            ..stop.rect
        };
        let intent = self.press_at(seen.middle(), setup, session);
        // The pointer is not there: nothing stays lit, but a list open or a capture that waits.
        if self.open_popup().is_none() {
            let _ = self.take_event(widgets::pointer_gone(Mods::NONE), setup, session);
        }
        if !self
            .typed_stop()
            .is_some_and(|typed| typed.group == id.group)
        {
            self.frame.go_to(id);
        }
        intent
    }

    /// Plays the part `id` as a command asks ([`Self::played`]), and what its window is to ask
    /// once it was.
    pub(crate) fn play_part(
        &mut self,
        part: (StopId, Option<&str>),
        setup: (&Text, &Look),
        session: &Session,
    ) -> Option<ConfigIntent> {
        let intent = self.played(part, setup, session)?;
        Some(self.settled(intent, session))
    }

    /// Plays the part `id`: pressed, or given `words` (a field typed whole, a
    /// choice or a page by its words, a rail by its number). What the editor is to do; none when
    /// the window has no such part to play, or none that takes those words.
    fn played(
        &mut self,
        (id, words): (StopId, Option<&str>),
        setup: (&Text, &Look),
        session: &Session,
    ) -> Option<ConfigIntent> {
        // The question before closing asked: nothing else is played until its answer.
        if self.asking {
            return None;
        }
        // A list open, or a capture that waits, on another line takes every press: closed first.
        if let Some(open) = self.open_popup()
            && (words.is_some() || row_of(id) != Some(open))
        {
            let _ = self.take_event(Event::Key(Key::Escape, Mods::NONE), setup, session);
        }
        let (text, look) = setup;
        self.end_gesture(setup);
        self.laid(text, look);
        self.place(look);
        self.list_stops(setup);
        let stop = self.stop(id).filter(|stop| stop.enabled).copied()?;
        let Some(words) = words else {
            if stop.role == StopRole::Field {
                self.lose_focus(text, look);
                self.land(id, setup);
                return Some(ConfigIntent::None);
            }
            return Some(self.press_stop(id, setup, session));
        };
        match stop.role {
            StopRole::Field => {
                self.lose_focus(text, look);
                self.land(id, setup);
                for event in [Event::Text(words), Event::Key(Key::Enter, Mods::NONE)] {
                    let _ = self.take_event(event, setup, session);
                }
                Some(ConfigIntent::None)
            }
            StopRole::List => {
                let page = self.pages.iter().position(|page| page.title == words)?;
                self.choose(page, text, look);
                Some(ConfigIntent::None)
            }
            StopRole::Choice | StopRole::Slider => {
                let index = row_of(id)?;
                let row = self.rows.get_mut(index)?;
                let staged = match &mut row.control {
                    Control::Choice(_, options, chosen) => {
                        let now = options.iter().position(|option| *option == words)?;
                        choose_option(chosen, now)
                    }
                    control => {
                        let number = words
                            .parse()
                            .ok()
                            .filter(|number: &f64| number.is_finite())?;
                        let value = Value::Number(number);
                        show_value(control, &value);
                        Some(value)
                    }
                };
                if staged.is_some() {
                    row.staged = staged;
                    self.foresee(index);
                }
                Some(ConfigIntent::None)
            }
            _ => None,
        }
    }

    /// Writes in `said` what the window shows ([`WindowSaid`]).
    pub(crate) fn say(&mut self, said: &mut WindowSaid, setup: (&Text, &Look)) {
        self.laid(setup.0, setup.1);
        self.list_stops(setup);
        self.framed(|spec| {
            let page = spec.page.unwrap_or_default();
            said.begin(spec.title, page.title, page.help);
        });
        let focused = self.typed_stop().or(self.frame.at());
        for stop in &self.stops {
            self.say_part(stop, focused == Some(stop.id), said);
            if self.guards(stop.id) {
                said.guard();
            }
        }
    }

    /// Whether the part `id` changes a setting marked `admin`, or writes one that waits: only a
    /// person plays it.
    fn guards(&self, id: StopId) -> bool {
        match row_of(id) {
            Some(index) => self.guards_line(index),
            None => {
                let writes = [FootRole::Apply, FootRole::Act].map(StopId::foot);
                writes.contains(&id) && self.guarded_waits()
            }
        }
    }

    /// Whether the setting of the line `index` is marked `admin`.
    pub(crate) fn guards_line(&self, index: usize) -> bool {
        self.rows.get(index).is_some_and(|row| row.guarded)
    }

    /// Writes in `said` the part `stop`, the keys on it (`here`) or not: its name, what it holds.
    fn say_part(&self, stop: &WindowStop, here: bool, said: &mut WindowSaid) {
        let (id, language) = (stop.id, self.language);
        if id.group == StopId::FOOT {
            let role = FootRole::ALL.get(id.item).copied();
            let buttons = foot_buttons(&self.words);
            let button = buttons.iter().find(|button| Some(button.role) == role);
            said.part(stop, here, ("", button.map_or("", |button| button.words)));
            return;
        }
        let Some(index) = row_of(id) else {
            match (id.group, id.item) {
                _ if id == SEARCH => {
                    let value = said.part(stop, here, ("", self.words[3]));
                    value.push_str(self.search.text());
                }
                _ if id == PAGES => {
                    let title = Label::SetTitle.text(language);
                    let value = said.part(stop, here, ("", title));
                    let shown = self.pages.get(self.page).filter(|_| !self.searching());
                    value.push_str(shown.map_or("", |page| page.title));
                    for page in &self.pages {
                        said.choice(page.title);
                    }
                }
                (TARGET, rank) => {
                    let words = self.target_words.get(rank).map_or("", |words| words.0);
                    let on = TARGETS.get(rank) == Some(&self.target);
                    let _ = write!(said.part(stop, here, ("", words)), "{on}");
                }
                (SECTION, rank) => {
                    if let Some(section) = self.sections.get(rank) {
                        let value = said.part(stop, here, ("", &section.title));
                        let _ = write!(value, "{}", section.head.open);
                    }
                }
                _ => {
                    said.part(stop, here, ("", Label::ShortcutReplace.text(language)));
                }
            }
            return;
        };
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let line = row.said.title();
        match id.item {
            StopId::RESET => {
                said.part(stop, here, (line, Label::TipBackToDefault.text(language)));
            }
            StopId::NOTE => {
                let action = row.said.note().map_or("", |(_, action, _)| action);
                said.part(stop, here, (line, action));
            }
            item => {
                let (part, shaped) = match &row.control {
                    Control::Shaped(shaped) => {
                        let (name, words) = shaped.field.part_said(item);
                        (name, Some(words))
                    }
                    Control::Action(_, words) => (*words, None),
                    _ => ("", None),
                };
                let value = said.part(stop, here, (line, part));
                match shaped {
                    Some(words) => value.push_str(&words),
                    None => write_held(value, &row.control, item),
                }
                if let Control::Choice(_, options, _) = &row.control {
                    for option in options {
                        said.choice(option);
                    }
                }
            }
        }
    }
}

/// Writes after `out` what the part `item` of `control` holds, as a command writes it back.
fn write_held(out: &mut String, control: &Control, item: usize) {
    let _ = match control {
        Control::Toggle(_, on) => write!(out, "{on}"),
        Control::Choice(_, options, chosen) => {
            write!(out, "{}", options.get(*chosen).copied().unwrap_or_default())
        }
        Control::Number(field, _) => write!(out, "{}", field.value()),
        Control::SliderField(pair, _) => write!(out, "{}", pair.field.value()),
        Control::Slider(_, _, value, _) => write!(out, "{value}"),
        Control::Text(field) => write!(out, "{}", field.text()),
        Control::Color(field) => {
            write_colour(out, field.color());
            Ok(())
        }
        Control::Capture(shortcut) => {
            let mut words = Small::new();
            if let Some(Some(combination)) = shortcut.shown().get(item).copied() {
                widgets::shortcut_words(&mut words, combination, &command::KEY_WORDS);
            }
            write!(out, "{}", words.as_str())
        }
        Control::Shaped(_) | Control::Action(..) | Control::Readout(_) | Control::None => Ok(()),
    };
}
