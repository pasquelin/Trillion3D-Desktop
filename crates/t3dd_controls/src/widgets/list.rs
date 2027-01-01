//! A setting that holds several values. [`ListField`]: one field a line, each moved up, moved down
//! or removed by its buttons, and a button that adds one at the end; a list whose count is fixed
//! (the three parts of a direction) shows its fields alone. [`CheckList`]: values taken among a few
//! known ones, a box to check for each. Both keep their least and their most: the button that
//! would pass them cannot be played. The line that places them puts the default back
//! ([`super::ResetButton`]).

use super::entry::{Entry, EntryIntent};
use super::{
    Button, ButtonKind, ButtonState, Checkbox, Cursor, EntrySpec, EntryValue, Event, Intent, Look,
    Rect, StopId, StopRole, ToolButton, ToolHost, Words,
};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::HALVES;
use crate::text::{Cut, Text};

/// What a control of several parts gives for each part Tab reaches: its number, what it is, where it
/// lies, whether it can be played now.
pub type EachPart<'a> = dyn FnMut(usize, StopRole, Rect, bool) + 'a;

/// What a list holds: its lines, how many, and the words of the button that adds one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListSpec {
    /// What each line holds.
    pub entry: EntrySpec,
    /// The fewest lines.
    pub least: usize,
    /// The most lines.
    pub most: usize,
    /// The words of the button that adds a line.
    pub add: &'static str,
}

/// Fixed (structure): the buttons of a line, from its field: up, down, remove.
const LINE_BUTTONS: [Icon; 3] = [Icon::ChevronUp, Icon::ChevronDown, Icon::Trash];

/// Fixed (structure): the parts of a line Tab reaches, numbered in a row: its field, its buttons.
const LINE_PARTS: usize = 1 + LINE_BUTTONS.len();

/// Fixed (structure): the number of the button that adds a line: the same however many they are.
pub(super) const ADD_PART: usize = StopId::ADD;

/// A line of a list: its field and the presses of its buttons ([`LINE_BUTTONS`]).
#[derive(Clone, Debug)]
struct Line {
    entry: Entry,
    buttons: [ButtonState; LINE_BUTTONS.len()],
}

/// The state of a list, kept by the caller.
#[derive(Clone, Debug)]
pub struct ListField {
    spec: ListSpec,
    lines: Vec<Line>,
    add: ButtonState,
    /// The width of the button that adds a line ([`Self::measure`]).
    add_width: i64,
    disabled: bool,
}

/// The height from the top of a line to the top of the next.
fn pitch(look: &Look) -> i64 {
    look.control + look.gap / HALVES
}

/// The rectangle of the line `index` of a list at `rect`.
fn line_rect(rect: Rect, index: usize, look: &Look) -> Rect {
    let top = rect.y + index as i64 * pitch(look);
    Rect::new(rect.x, top, rect.w, look.control)
}

/// The height of `count` lines, a space between them.
fn lines_height(count: usize, look: &Look) -> i64 {
    (count as i64 * pitch(look) - look.gap / HALVES).max(0)
}

impl ListField {
    /// An empty list of `spec`.
    pub fn new(spec: ListSpec) -> Self {
        Self {
            spec,
            lines: Vec::new(),
            add: ButtonState::default(),
            add_width: 0,
            disabled: false,
        }
    }

    /// Whether its count is fixed: no line is added, moved nor removed.
    fn fixed(&self) -> bool {
        self.spec.least == self.spec.most
    }

    /// Shows `values`, unless one of its lines is being used. A line kept keeps its presses.
    pub fn set(&mut self, values: &[EntryValue]) {
        if self.is_editing() || self.is_held() {
            return;
        }
        let spec = self.spec.entry;
        self.lines.resize_with(values.len(), || Line {
            entry: Entry::new(&spec),
            buttons: Default::default(),
        });
        for (line, value) in self.lines.iter_mut().zip(values) {
            line.entry.set(value);
        }
        self.refresh();
    }

    /// Its values, in order; a line left empty holds none.
    pub fn values(&self) -> Vec<EntryValue> {
        self.lines
            .iter()
            .filter(|line| !line.entry.is_empty())
            .map(|line| line.entry.value())
            .collect()
    }

    /// Measures its words: once for a look and a text, before it is placed.
    pub fn measure(&mut self, (text, look): (&Text, &Look)) {
        self.add_width = Button::width_with(
            text,
            look,
            (self.spec.add, ButtonKind::Neutral, Some(Icon::Plus)),
        );
    }

    /// Its height: its lines, and the button that adds one under them.
    pub fn height(&self, look: &Look) -> i64 {
        lines_height(self.lines.len() + usize::from(!self.fixed()), look)
    }

    /// How many lines it shows.
    pub fn lines(&self) -> usize {
        self.lines.len()
    }

    /// Whether one of its lines is typed in.
    pub fn is_editing(&self) -> bool {
        self.edited().is_some()
    }

    /// The line typed in.
    fn edited(&self) -> Option<usize> {
        self.lines.iter().position(|line| line.entry.is_editing())
    }

    /// Whether the pointer holds one of its lines (a number dragged).
    pub fn is_held(&self) -> bool {
        self.lines.iter().any(|line| line.entry.is_held())
    }

    /// The rectangle of the line typed in, of the list at `rect`: what the view keeps shown.
    pub fn edited_rect(&self, rect: Rect, look: &Look) -> Option<Rect> {
        self.edited().map(|index| line_rect(rect, index, look))
    }

    /// Its window got the focus back.
    pub fn focus_back(&mut self) {
        for line in &mut self.lines {
            line.entry.focus_back();
        }
    }

    /// Makes it inactive (`disabled`) or active again.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        self.refresh();
    }

    /// The parts of the list at `rect` Tab reaches, in their order, each given to `each`: the field
    /// of a line, its buttons, then the button that adds one.
    pub(super) fn stops(&self, rect: Rect, look: &Look, each: &mut EachPart<'_>) {
        for (index, line) in self.lines.iter().enumerate() {
            let first = index * LINE_PARTS;
            let (field, places) = self.parts(line_rect(rect, index, look), look);
            each(first, StopRole::Field, field, !self.disabled);
            if self.fixed() {
                continue;
            }
            for (rank, (button, place)) in line.buttons.iter().zip(places).enumerate() {
                let part = first + 1 + rank;
                each(part, StopRole::Button, place, !button.disabled());
            }
        }
        if let Some(place) = self.add_rect(rect, look) {
            each(ADD_PART, StopRole::Button, place, !self.add.disabled());
        }
    }

    /// The part typed in ([`Self::stops`]).
    pub(super) fn edited_part(&self) -> Option<usize> {
        self.edited().map(|index| index * LINE_PARTS)
    }

    /// Begins the typing of the field of number `part`, all its text selected; nothing for another
    /// part.
    pub(super) fn start_part(&mut self, part: usize, look: &Look) {
        let spec = self.spec.entry;
        if part.is_multiple_of(LINE_PARTS)
            && let Some(line) = self.lines.get_mut(part / LINE_PARTS)
        {
            line.entry.start(&spec, look);
        }
    }

    /// The value the part `part` shows, in words: that of the line of a field.
    pub(super) fn part_words(&self, part: usize) -> String {
        if !part.is_multiple_of(LINE_PARTS) {
            return String::new();
        }
        let line = self.lines.get(part / LINE_PARTS);
        line.map_or_else(String::new, |line| line.entry.words())
    }

    /// What each of its buttons can play now: the first line not up, the last not down, none
    /// removed at the least, none added at the most.
    fn refresh(&mut self) {
        let count = self.lines.len();
        let disabled = self.disabled;
        let kept = count <= self.spec.least;
        for (index, line) in self.lines.iter_mut().enumerate() {
            line.entry.set_disabled(disabled);
            let [up, down, remove] = &mut line.buttons;
            up.set_disabled(disabled || index == 0);
            down.set_disabled(disabled || index + 1 == count);
            remove.set_disabled(disabled || kept);
        }
        self.add.set_disabled(disabled || count >= self.spec.most);
    }

    /// The field and the buttons of the line at `line`.
    fn parts(&self, line: Rect, look: &Look) -> (Rect, [Rect; LINE_BUTTONS.len()]) {
        if self.fixed() {
            return (line, Default::default());
        }
        let (side, _) = ToolButton::sizes(look, ToolHost::Row);
        let step = side + look.gap / HALVES;
        let count = LINE_BUTTONS.len() as i64;
        let first = line.right() - count * step + look.gap / HALVES;
        let buttons = std::array::from_fn(|rank| {
            Rect::new(first + rank as i64 * step, line.centred_y(side), side, side)
        });
        let field = Rect {
            w: (first - look.gap - line.x).max(0),
            ..line
        };
        (field, buttons)
    }

    /// The button that adds a line, of the list at `rect`; none for a fixed count.
    fn add_rect(&self, rect: Rect, look: &Look) -> Option<Rect> {
        (!self.fixed()).then(|| {
            let line = line_rect(rect, self.lines.len(), look);
            Rect {
                w: self.add_width.min(line.w),
                ..line
            }
        })
    }

    /// Takes `event` for the list at `rect`; whether its values changed.
    pub fn event(&mut self, event: Event<'_>, rect: Rect, (text, look): (&Text, &Look)) -> bool {
        let spec = self.spec.entry;
        let fixed = self.fixed();
        let mut changed = false;
        let mut pressed = None;
        for index in 0..self.lines.len() {
            let (field, places) = self.parts(line_rect(rect, index, look), look);
            let line = &mut self.lines[index];
            // The keys go to the line in use alone.
            if event.is_pointer() || line.entry.is_editing() || line.entry.is_held() {
                let intent = line.entry.event(event, field, &spec, (text, look));
                changed |= intent == EntryIntent::Given;
            }
            if !fixed && event.is_pointer() {
                for (rank, (button, place)) in line.buttons.iter_mut().zip(places).enumerate() {
                    if button.event(event, place) == Intent::Pressed {
                        pressed = Some((index, rank));
                    }
                }
            }
        }
        if let Some((index, rank)) = pressed {
            match rank {
                0 => self.lines.swap(index - 1, index),
                1 => self.lines.swap(index, index + 1),
                _ => {
                    self.lines.remove(index);
                }
            }
            changed = true;
        }
        let added = event.is_pointer()
            && self
                .add_rect(rect, look)
                .is_some_and(|place| self.add.event(event, place) == Intent::Pressed);
        // A line left empty holds nothing: it goes, once the press that left it is let go, so that
        // no button moves under the pointer.
        if !matches!(event, Event::Down(..)) && !fixed {
            let edited = |line: &Line| line.entry.is_editing() || !line.entry.is_empty();
            self.lines.retain(edited);
        }
        if added {
            let mut entry = Entry::new(&spec);
            entry.start(&spec, look);
            // A number is there as it is added; a text once it is typed.
            changed |= !entry.is_empty();
            self.lines.push(Line {
                entry,
                buttons: Default::default(),
            });
        }
        self.refresh();
        changed
    }

    /// What the pointer looks like at `point` of the list at `rect`.
    pub fn cursor_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> Cursor {
        for (index, line) in self.lines.iter().enumerate() {
            let (field, places) = self.parts(line_rect(rect, index, look), look);
            if field.contains(point) {
                return line.entry.cursor();
            }
            for (button, place) in line.buttons.iter().zip(places) {
                if place.contains(point) {
                    return button.cursor();
                }
            }
        }
        match self.add_rect(rect, look) {
            Some(place) if place.contains(point) => self.add.cursor(),
            _ => Cursor::Default,
        }
    }

    /// Whether a press at `point` of the list at `rect` gives it the keys: on a field, or on the
    /// button that adds one.
    pub fn typed_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> bool {
        let on_field = |index| {
            let (field, _) = self.parts(line_rect(rect, index, look), look);
            field.contains(point)
        };
        (0..self.lines.len()).any(on_field)
            || self.lines.len() < self.spec.most
                && self
                    .add_rect(rect, look)
                    .is_some_and(|place| place.contains(point))
    }

    /// Draws the list at `rect`.
    pub fn draw(&mut self, canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect) {
        let spec = self.spec.entry;
        let fixed = self.fixed();
        for index in 0..self.lines.len() {
            let (field, places) = self.parts(line_rect(rect, index, look), look);
            let line = &mut self.lines[index];
            line.entry.draw(canvas, (text, look), field, &spec);
            if fixed {
                continue;
            }
            for ((button, place), icon) in line.buttons.iter().zip(places).zip(LINE_BUTTONS) {
                ToolButton::draw_kept(
                    canvas,
                    (text, look),
                    (ToolHost::Row, icon),
                    (place.x, place.y),
                    button,
                    (false, false, None),
                );
            }
        }
        if let Some(place) = self.add_rect(rect, look) {
            let said = (self.spec.add, ButtonKind::Neutral, Some(Icon::Plus));
            Button::draw_with(canvas, (text, look), place, said, &self.add);
        }
    }
}

/// The state of a list of known values picked by their boxes, kept by the caller.
#[derive(Clone, Debug)]
pub struct CheckList {
    names: Vec<String>,
    boxes: Vec<Checkbox>,
    /// The ranks picked, in the order the value holds them: one picked goes after the others.
    picked: Vec<usize>,
    /// The fewest and the most picked.
    bounds: (usize, usize),
    disabled: bool,
}

impl CheckList {
    /// The values `names`, none picked, `least` to `most` of them.
    pub fn new(names: Vec<String>, (least, most): (usize, usize)) -> Self {
        Self {
            boxes: vec![Checkbox::new(); names.len()],
            names,
            picked: Vec::new(),
            bounds: (least, most),
            disabled: false,
        }
    }

    /// Shows the ranks `picked`.
    pub fn set(&mut self, picked: &[usize]) {
        self.picked.clear();
        self.picked.extend_from_slice(picked);
        self.refresh();
    }

    /// The ranks picked, in the order of the value.
    pub fn picked(&self) -> &[usize] {
        &self.picked
    }

    /// Its height: a line a value.
    pub fn height(&self, look: &Look) -> i64 {
        lines_height(self.names.len(), look)
    }

    /// Makes it inactive (`disabled`) or active again.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        self.refresh();
    }

    /// What each box can play now: none left under the least, none picked past the most.
    fn refresh(&mut self) {
        let (least, most) = self.bounds;
        let count = self.picked.len();
        for (rank, state) in self.boxes.iter_mut().enumerate() {
            let stuck = if self.picked.contains(&rank) {
                count <= least
            } else {
                count >= most
            };
            state.set_disabled(self.disabled || stuck);
        }
    }

    /// Takes `event` for the list at `rect`; whether what is picked changed. A press on the words
    /// of a value turns its box too.
    pub fn event(&mut self, event: Event<'_>, rect: Rect, look: &Look) -> bool {
        if !event.is_pointer() {
            return false;
        }
        let mut turned = None;
        for (rank, state) in self.boxes.iter_mut().enumerate() {
            let on = self.picked.contains(&rank);
            if let Intent::Toggled(now) = state.event(event, line_rect(rect, rank, look), on) {
                turned = Some((rank, now));
            }
        }
        let Some((rank, now)) = turned else {
            return false;
        };
        if now {
            self.picked.push(rank);
        } else {
            self.picked.retain(|picked| *picked != rank);
        }
        self.refresh();
        true
    }

    /// The boxes of the list at `rect`, in their order, each given to `each` by its rank.
    pub(super) fn stops(&self, rect: Rect, look: &Look, each: &mut EachPart<'_>) {
        for (rank, state) in self.boxes.iter().enumerate() {
            let place = Checkbox::at_start(look, line_rect(rect, rank, look));
            each(rank, StopRole::Check, place, !state.disabled());
        }
    }

    /// The name of the value of rank `rank`, and whether it is picked.
    pub(super) fn part_said(&self, rank: usize) -> (&str, bool) {
        (
            self.names.get(rank).map_or("", String::as_str),
            self.picked.contains(&rank),
        )
    }

    /// What the pointer looks like at `point` of the list at `rect`.
    pub fn cursor_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> Cursor {
        self.boxes
            .iter()
            .enumerate()
            .find(|(rank, _)| line_rect(rect, *rank, look).contains(point))
            .map_or(Cursor::Default, |(_, state)| state.cursor())
    }

    /// Draws the list at `rect`: a box and the words of its value a line.
    pub fn draw(&self, canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect) {
        for (rank, (state, name)) in self.boxes.iter().zip(&self.names).enumerate() {
            let line = line_rect(rect, rank, look);
            let on = self.picked.contains(&rank);
            draw_checked(
                canvas,
                (text, look),
                line,
                (state, on),
                (name, self.disabled),
            );
        }
    }
}

/// Draws the box `state` at the start of `line`, ticked if `on`, and its words after it.
pub(super) fn draw_checked(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    line: Rect,
    (state, on): (&Checkbox, bool),
    (words, faded): (&str, bool),
) {
    let place = Checkbox::at_start(look, line);
    state.draw(canvas, (text, look), place, on);
    let x = place.right() + look.gap;
    Words::write_at(
        canvas,
        text,
        (x, text.centred(look.setting_style, line.y, line.h)),
        (look.setting_style, look.faded(look.text, faded)),
        words,
        ((line.right() - x).max(0), Cut::End),
    );
}
