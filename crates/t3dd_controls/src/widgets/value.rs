//! The value of a setting no plain field holds ([`ValueField`]): one that may be absent (a box
//! « none » before its field), a rate or a whole number written as digits, a color of light, a
//! list ([`ListField`]), values picked among known ones ([`CheckList`]). A caller gives it a
//! [`ValueSpec`], places it (`width`, `height`), gives it the events and reads its value back: it
//! never tells these kinds apart itself.

use t3dd_math::color::{TransferCurve, TransferMath};

use super::entry::{Entry, EntryIntent};
use super::list::{ADD_PART, EachPart, draw_checked};
use super::{
    CheckList, Checkbox, ColorField, ColorIntent, Cursor, EntrySpec, EntryValue, Event, Intent,
    ListField, ListSpec, Look, NumberField, NumberSpec, Rect, StopRole,
};
use crate::canvas::{Canvas, Pixel, rgb};
use crate::numbers::{HALVES, RGB_CHANNELS};
use crate::text::Text;

/// What a value field holds.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueSpec {
    /// One value, typed.
    Entry(EntrySpec),
    /// Several values, a line each.
    List(ListSpec),
    /// Values picked among these names, at least and at most so many.
    Checks(Vec<String>, (usize, usize)),
    /// A color as the screen takes it, each part from 0 to 1.
    Color,
    /// A color of light, linear: the color of a swatch, times the number of its field.
    Light(NumberSpec),
}

/// The value of a value field.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    /// None, of a field that may be absent.
    Absent,
    /// Of [`ValueSpec::Entry`].
    One(EntryValue),
    /// Of [`ValueSpec::List`].
    List(Vec<EntryValue>),
    /// Of [`ValueSpec::Checks`]: the ranks picked, in the order of the value.
    Picked(Vec<usize>),
    /// Of [`ValueSpec::Color`] and [`ValueSpec::Light`]: red, green, blue.
    Color([f64; RGB_CHANNELS]),
}

/// What an event meant to a value field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ValueIntent {
    /// Nothing for the caller.
    None,
    /// Its value is another now ([`ValueField::value`]).
    Changed,
    /// What its swatch meant: its picker opens in a window of the caller
    /// ([`ValueField::color_field`]).
    Color(ColorIntent),
}

/// The control of the kind of a value field.
#[derive(Debug)]
enum Part {
    Entry(Entry, EntrySpec),
    List(ListField),
    Checks(CheckList),
    Color {
        swatch: Box<ColorField>,
        /// The number the color is multiplied by, for a light.
        strength: Option<(NumberField, NumberSpec)>,
        /// The value shown, exact, as long as neither the swatch nor the number changes it.
        exact: [f64; RGB_CHANNELS],
        /// The number `exact` was made with: the one typed is another until it is validated.
        scale: f64,
        /// The value last given by the caller or by the number: what the color of its swatch, taken
        /// again, gives back whole, never rounded to the bytes of the swatch.
        given: Given,
    },
}

/// A color given to a field: the pixel its swatch shows, its exact parts, the number they were made
/// with.
#[derive(Clone, Copy, Debug, Default)]
struct Given {
    pixel: Pixel,
    parts: [f64; RGB_CHANNELS],
    scale: f64,
}

/// The box « none » of a value that may be absent.
#[derive(Debug)]
struct Absence {
    state: Checkbox,
    on: bool,
    /// Its box was just unticked: the value is typed first, and nothing typed ticks it again.
    awaited: bool,
    words: &'static str,
    /// The width of its box, of its words and of the space after them ([`ValueField::width`]).
    width: i64,
}

/// Fixed (structure): the number of the box « none » among the parts of a value ([`ValueField::stops`]);
/// those of its field come after it.
const NONE_PART: usize = 0;

/// Fixed (structure): the parts of the field of a color: its swatch, its strength.
const SWATCH: usize = 0;
/// Fixed (structure): see [`SWATCH`].
const STRENGTH: usize = 1;

/// The number among the parts of a value of the part `inner` of its field.
const fn part_of(inner: usize) -> usize {
    inner.saturating_add(NONE_PART + 1)
}

/// The part of the field of the part `part` of a value; none for its box « none ».
const fn inner_part(part: usize) -> Option<usize> {
    if part == ADD_PART {
        Some(part)
    } else {
        part.checked_sub(NONE_PART + 1)
    }
}

/// The state of a value field, kept by the caller.
#[derive(Debug)]
pub struct ValueField {
    absence: Option<Absence>,
    part: Part,
    disabled: bool,
}

/// The swatch of the parts `color` divided by `strength`: linear when they are of a light.
fn swatch_of(color: [f64; RGB_CHANNELS], strength: Option<f64>) -> Pixel {
    let byte = |part: f64| {
        let shown = match strength {
            Some(strength) if strength > 0.0 => {
                f64::from(TransferCurve::Srgb.encode((part / strength) as f32))
            }
            Some(_) => 1.0,
            None => part,
        };
        (shown.clamp(0.0, 1.0) * f64::from(u8::MAX)).round() as u8
    };
    let [red, green, blue] = color.map(byte);
    rgb(red, green, blue)
}

/// The parts, from 0 to 1, of the pixel `color`: linear for a light.
fn parts_of([blue, green, red, _]: Pixel, light: bool) -> [f64; RGB_CHANNELS] {
    [red, green, blue].map(|byte| {
        let shown = f64::from(byte) / f64::from(u8::MAX);
        if light {
            f64::from(TransferCurve::Srgb.decode(shown as f32))
        } else {
            shown
        }
    })
}

impl ValueField {
    /// A field of `spec`; with `none`, the words of its box « none », when the value may be
    /// absent. Off the images: it allocates the storage of its texts.
    pub fn new(spec: ValueSpec, none: Option<&'static str>) -> Self {
        let color = |strength: Option<NumberSpec>| {
            let mut swatch = ColorField::new(Pixel::default(), None);
            swatch.swatch_only = true;
            Part::Color {
                swatch: Box::new(swatch),
                strength: strength.map(|spec| (NumberField::new(1.0), spec)),
                exact: [0.0; RGB_CHANNELS],
                scale: 1.0,
                given: Given::default(),
            }
        };
        Self {
            absence: none.map(|words| Absence {
                state: Checkbox::new(),
                on: false,
                awaited: false,
                words,
                width: 0,
            }),
            part: match spec {
                ValueSpec::Entry(spec) => Part::Entry(Entry::new(&spec), spec),
                ValueSpec::List(spec) => Part::List(ListField::new(spec)),
                ValueSpec::Checks(names, bounds) => Part::Checks(CheckList::new(names, bounds)),
                ValueSpec::Color => color(None),
                ValueSpec::Light(spec) => color(Some(spec)),
            },
            disabled: false,
        }
    }

    /// Whether its box « none » is ticked.
    fn absent(&self) -> bool {
        self.absence.as_ref().is_some_and(|absence| absence.on)
    }

    /// Shows `value`, unless it is being used; a value of another kind changes nothing.
    pub fn set(&mut self, value: &FieldValue) {
        if self.is_editing() || self.is_held() {
            return;
        }
        if let Some(absence) = &mut self.absence {
            absence.on = *value == FieldValue::Absent;
            absence.awaited = false;
        }
        match (&mut self.part, value) {
            (Part::Entry(entry, _), FieldValue::One(value)) => entry.set(value),
            (Part::List(list), FieldValue::List(values)) => list.set(values),
            (Part::Checks(checks), FieldValue::Picked(picked)) => checks.set(picked),
            (
                Part::Color {
                    swatch,
                    strength,
                    exact,
                    scale,
                    given,
                },
                FieldValue::Color(color),
            ) => {
                *exact = *color;
                *scale = 1.0;
                if let Some((field, _)) = strength {
                    *scale = color.iter().copied().fold(0.0, f64::max);
                    field.set(*scale);
                }
                let pixel = swatch_of(*color, strength.is_some().then_some(*scale));
                swatch.set(pixel);
                *given = Given {
                    pixel,
                    parts: *color,
                    scale: *scale,
                };
            }
            _ => {}
        }
        self.refresh();
    }

    /// Its value.
    pub fn value(&self) -> FieldValue {
        if self.absent() {
            return FieldValue::Absent;
        }
        match &self.part {
            // Emptied, a value that may be absent is.
            Part::Entry(entry, _) if self.absence.is_some() && entry.is_empty() => {
                FieldValue::Absent
            }
            Part::Entry(entry, _) => FieldValue::One(entry.value()),
            Part::List(list) => FieldValue::List(list.values()),
            Part::Checks(checks) => FieldValue::Picked(checks.picked().to_vec()),
            Part::Color { exact, .. } => FieldValue::Color(*exact),
        }
    }

    /// Whether it lies under the words of its line, across it: several values, a line each.
    pub fn is_tall(&self) -> bool {
        matches!(self.part, Part::List(_) | Part::Checks(_))
    }

    /// How many lines it shows: those of its list, one for one value.
    pub fn lines(&self) -> usize {
        match &self.part {
            Part::List(list) => list.lines(),
            Part::Checks(_) | Part::Entry(..) | Part::Color { .. } => 1,
        }
    }

    /// Its height: a control, or its lines, its box « none » above them.
    pub fn height(&self, look: &Look) -> i64 {
        let lines = match &self.part {
            Part::List(list) => list.height(look),
            Part::Checks(checks) => checks.height(look),
            Part::Entry(..) | Part::Color { .. } => return look.control,
        };
        let above = if self.absence.is_some() {
            look.control + look.gap / HALVES
        } else {
            0
        };
        above + lines
    }

    /// The width it takes at the end of its line, its field `field` wide; none for one that lies
    /// across its line ([`Self::is_tall`]). Measures its words: asked once for a look and a text,
    /// before it is placed.
    pub fn width(&mut self, (text, look): (&Text, &Look), field: i64) -> Option<i64> {
        if let Some(absence) = &mut self.absence {
            let words = text.width(look.setting_style, absence.words);
            absence.width = look.tick + look.gap + words + look.gap;
        }
        let own = match &mut self.part {
            Part::List(list) => {
                list.measure((text, look));
                return None;
            }
            Part::Checks(_) => return None,
            Part::Entry(..) => field,
            Part::Color { strength: None, .. } => look.setting_controls.swatch,
            Part::Color { .. } => look.setting_controls.swatch + look.gap + field,
        };
        Some(self.absence.as_ref().map_or(0, |absence| absence.width) + own)
    }

    /// Its box « none » and its field, of the control at `rect`.
    fn places(&self, rect: Rect, look: &Look) -> (Rect, Rect) {
        let Some(absence) = &self.absence else {
            return (Rect::default(), rect);
        };
        if self.is_tall() {
            let (none, _) = rect.split_top(look.control);
            let (_, field) = rect.split_top(look.control + look.gap / HALVES);
            return (none, field);
        }
        let width = absence.width.min(rect.w);
        (
            Rect {
                w: (width - look.gap).max(0),
                ..rect
            },
            Rect::new(rect.x + width, rect.y, rect.w - width, rect.h),
        )
    }

    /// The swatch and the number of a color whose field is `field`.
    fn color_places(field: Rect, look: &Look, light: bool) -> (Rect, Rect) {
        let width = if light {
            look.setting_controls.swatch.min(field.w)
        } else {
            field.w
        };
        let number = (field.w - width - look.gap).max(0);
        (
            Rect { w: width, ..field },
            Rect::new(field.right() - number, field.y, number, field.h),
        )
    }

    /// Makes it inactive (`disabled`) or active again.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        self.refresh();
    }

    /// What of it can be played: nothing disabled, only its box while its value is absent.
    fn refresh(&mut self) {
        let closed = self.disabled || self.absent();
        if let Some(absence) = &mut self.absence {
            absence.state.set_disabled(self.disabled);
        }
        match &mut self.part {
            Part::Entry(entry, _) => entry.set_disabled(closed),
            Part::List(list) => list.set_disabled(closed),
            Part::Checks(checks) => checks.set_disabled(closed),
            Part::Color {
                swatch, strength, ..
            } => {
                swatch.disabled = closed;
                if let Some((field, _)) = strength {
                    field.disabled = closed;
                }
            }
        }
    }

    /// Whether it is typed in: the keys are its own.
    pub fn is_editing(&self) -> bool {
        match &self.part {
            Part::Entry(entry, _) => entry.is_editing(),
            Part::List(list) => list.is_editing(),
            Part::Checks(_) => false,
            Part::Color { strength, .. } => strength
                .as_ref()
                .is_some_and(|(field, _)| field.is_editing()),
        }
    }

    /// Whether the pointer holds it: a number of it pressed or dragged.
    pub fn is_held(&self) -> bool {
        match &self.part {
            Part::Entry(entry, _) => entry.is_held(),
            Part::List(list) => list.is_held(),
            Part::Checks(_) => false,
            Part::Color { strength, .. } => strength
                .as_ref()
                .is_some_and(|(field, _)| field.is_pressed()),
        }
    }

    /// The parts of the control at `rect` Tab reaches, in their order, each given to `each` by its
    /// number: its box « none » (`NONE_PART`), then those of its field. While its value is absent,
    /// its box alone can be played.
    pub fn stops(&self, rect: Rect, look: &Look, each: &mut EachPart<'_>) {
        let (none, field) = self.places(rect, look);
        let open = !self.disabled && !self.absent();
        if self.absence.is_some() {
            let place = Checkbox::at_start(look, none);
            each(NONE_PART, StopRole::Check, place, !self.disabled);
        }
        match &self.part {
            Part::Entry(..) => each(part_of(0), StopRole::Field, field, open),
            Part::List(list) => list.stops(field, look, &mut |part, role, place, plays| {
                each(part_of(part), role, place, plays);
            }),
            Part::Checks(checks) => checks.stops(field, look, &mut |rank, role, place, plays| {
                each(part_of(rank), role, place, plays);
            }),
            Part::Color { strength, .. } => {
                let (swatch, number) = Self::color_places(field, look, strength.is_some());
                each(part_of(SWATCH), StopRole::Swatch, swatch, open);
                if strength.is_some() {
                    each(part_of(STRENGTH), StopRole::Field, number, open);
                }
            }
        }
    }

    /// The part typed in ([`Self::stops`]).
    pub fn edited_part(&self) -> Option<usize> {
        let part = match &self.part {
            Part::List(list) => list.edited_part()?,
            Part::Color { .. } => STRENGTH,
            Part::Entry(..) | Part::Checks(_) => 0,
        };
        self.is_editing().then(|| part_of(part))
    }

    /// Begins the typing of the field of number `part`, all its text selected; nothing for a part
    /// that is not typed in.
    pub fn start_part(&mut self, part: usize, look: &Look) {
        let Some(inner) = inner_part(part) else {
            return;
        };
        match &mut self.part {
            Part::Entry(entry, spec) => entry.start(spec, look),
            Part::List(list) => list.start_part(inner, look),
            Part::Checks(_) => {}
            Part::Color { strength, .. } => {
                if let Some((field, spec)) = strength.as_mut().filter(|_| inner == STRENGTH) {
                    field.start_typing(spec, look);
                }
            }
        }
    }

    /// Begins the typing of its first field, for a value just made present.
    fn start_first(&mut self, look: &Look) {
        let first = match &self.part {
            Part::Color { .. } => STRENGTH,
            _ => 0,
        };
        self.start_part(part_of(first), look);
    }

    /// The name of the part `part` (the words of its box; none for a field) and what it shows, in
    /// words: what a command reads of it.
    pub fn part_said(&self, part: usize) -> (&str, String) {
        let Some(inner) = inner_part(part) else {
            let words = self.absence.as_ref().map_or("", |absence| absence.words);
            return (words, self.absent().to_string());
        };
        match &self.part {
            Part::Entry(entry, _) => ("", entry.words()),
            Part::List(list) => ("", list.part_words(inner)),
            Part::Checks(checks) => {
                let (name, picked) = checks.part_said(inner);
                (name, picked.to_string())
            }
            Part::Color { exact, .. } if inner == SWATCH => {
                let [red, green, blue] = exact;
                ("", format!("{red} {green} {blue}"))
            }
            Part::Color { scale, .. } => ("", scale.to_string()),
        }
    }

    /// Its window got the focus back: typed in, it keeps the keys, its text selected.
    pub fn focus_back(&mut self) {
        match &mut self.part {
            Part::Entry(entry, _) => entry.focus_back(),
            Part::List(list) => list.focus_back(),
            Part::Checks(_) => {}
            Part::Color { strength, .. } => {
                if let Some((field, _)) = strength {
                    field.focus_back();
                }
            }
        }
    }

    /// The part typed in of the control at `rect`: what the view keeps shown when the whole is
    /// higher than it.
    pub fn edited_rect(&self, rect: Rect, look: &Look) -> Option<Rect> {
        match &self.part {
            Part::List(list) => list.edited_rect(self.places(rect, look).1, look),
            _ => self.is_editing().then_some(rect),
        }
    }

    /// Whether a press at `point` of the control at `rect` gives it the keys.
    pub fn typed_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> bool {
        if self.disabled {
            return false;
        }
        let (none, field) = self.places(rect, look);
        // Unticked, its field takes the keys at once.
        if self.absent() {
            return none.contains(point);
        }
        match &self.part {
            Part::Entry(..) => field.contains(point),
            Part::List(list) => list.typed_at(field, look, point),
            Part::Checks(_) => false,
            Part::Color { strength, .. } => {
                strength.is_some() && Self::color_places(field, look, true).1.contains(point)
            }
        }
    }

    /// The field of its color, whose picker the caller opens in a window; none for another kind.
    pub fn color_field(&mut self) -> Option<&mut ColorField> {
        match &mut self.part {
            Part::Color { swatch, .. } => Some(swatch),
            _ => None,
        }
    }

    /// Whether the picker of its color is open.
    pub fn picker_open(&self) -> bool {
        matches!(&self.part, Part::Color { swatch, .. } if swatch.is_open())
    }

    /// Its swatch shows another color: its value follows it. The color it was given, taken again,
    /// gives its exact parts back; a light put out takes a color at the strength of one.
    pub fn take_color(&mut self) {
        let Part::Color {
            swatch,
            strength,
            exact,
            scale,
            given,
        } = &mut self.part
        else {
            return;
        };
        if swatch.color() == given.pixel {
            (*exact, *scale) = (given.parts, given.scale);
        } else {
            if let Some((_, spec)) = strength
                && *scale <= 0.0
            {
                *scale = spec.constrain(1.0);
            }
            *exact = parts_of(swatch.color(), strength.is_some()).map(|part| part * *scale);
        }
        if let Some((field, _)) = strength {
            field.set(*scale);
        }
    }

    /// Takes `event` for the control at `rect`.
    pub fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        (text, look): (&Text, &Look),
    ) -> ValueIntent {
        let (none, field) = self.places(rect, look);
        if let Some(absence) = &mut self.absence
            && event.is_pointer()
            && let Intent::Toggled(on) = absence.state.event(event, none, absence.on)
        {
            absence.on = on;
            absence.awaited = !on;
            self.refresh();
            if on {
                return ValueIntent::Changed;
            }
            self.start_first(look);
            // What is not typed is a value already; a list is one too, its first line typed or not.
            if matches!(self.part, Part::Entry(..)) && self.is_editing() {
                return ValueIntent::None;
            }
            if let Some(absence) = &mut self.absence {
                absence.awaited = false;
            }
            return ValueIntent::Changed;
        }
        let changed = match &mut self.part {
            Part::Entry(entry, spec) => match entry.event(event, field, spec, (text, look)) {
                EntryIntent::None => false,
                ended => return self.entry_ended(ended),
            },
            Part::List(list) => list.event(event, field, (text, look)),
            Part::Checks(checks) => checks.event(event, field, look),
            Part::Color {
                swatch,
                strength,
                exact,
                scale,
                given,
            } => {
                let (place, number) = Self::color_places(field, look, strength.is_some());
                if let Some((field, spec)) = strength
                    && let Intent::Committed(now) = field.event(event, number, spec, look, text)
                    && now != *scale
                {
                    // The same color at another strength; put out, or lit again, it takes the color
                    // of its swatch.
                    *exact = if *scale > 0.0 && now > 0.0 {
                        exact.map(|part| part * (now / *scale))
                    } else {
                        parts_of(swatch.color(), true).map(|part| part * now)
                    };
                    *scale = now;
                    *given = Given {
                        pixel: swatch.color(),
                        parts: *exact,
                        scale: now,
                    };
                    return ValueIntent::Changed;
                }
                if !event.is_pointer() {
                    return ValueIntent::None;
                }
                return match swatch.event_field(event, place, look, text) {
                    ColorIntent::None => ValueIntent::None,
                    meant => ValueIntent::Color(meant),
                };
            }
        };
        if changed {
            ValueIntent::Changed
        } else {
            ValueIntent::None
        }
    }

    /// The typing of its one value ended: a value typed after its box « none » was unticked is
    /// given even as it began; nothing typed, or its typing given up, ticks it again.
    fn entry_ended(&mut self, ended: EntryIntent) -> ValueIntent {
        let Part::Entry(entry, _) = &self.part else {
            return ValueIntent::None;
        };
        let empty = entry.is_empty();
        let Some(absence) = &mut self.absence else {
            return if ended == EntryIntent::Given {
                ValueIntent::Changed
            } else {
                ValueIntent::None
            };
        };
        let awaited = std::mem::take(&mut absence.awaited);
        absence.on = empty || awaited && ended == EntryIntent::GivenUp;
        let changed = if awaited {
            !absence.on
        } else {
            ended == EntryIntent::Given
        };
        self.refresh();
        if changed {
            ValueIntent::Changed
        } else {
            ValueIntent::None
        }
    }

    /// What the pointer looks like at `point` of the control at `rect`.
    pub fn cursor_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> Cursor {
        let (none, field) = self.places(rect, look);
        if let Some(absence) = &self.absence
            && none.contains(point)
        {
            return absence.state.cursor();
        }
        match &self.part {
            Part::Entry(entry, _) => entry.cursor(),
            Part::List(list) => list.cursor_at(field, look, point),
            Part::Checks(checks) => checks.cursor_at(field, look, point),
            Part::Color {
                swatch, strength, ..
            } => {
                let (place, number) = Self::color_places(field, look, strength.is_some());
                match strength {
                    Some((field, _)) if number.contains(point) => field.cursor(),
                    _ => swatch.cursor_at(look, place, point),
                }
            }
        }
    }

    /// Draws the control at `rect`.
    pub fn draw(&mut self, canvas: &mut Canvas, setup: (&Text, &Look), rect: Rect) {
        let (text, look) = setup;
        let (none, field) = self.places(rect, look);
        if let Some(absence) = &self.absence {
            let said = (absence.words, self.disabled);
            draw_checked(canvas, setup, none, (&absence.state, absence.on), said);
        }
        match &mut self.part {
            Part::Entry(entry, spec) => entry.draw(canvas, setup, field, spec),
            Part::List(list) => list.draw(canvas, setup, field),
            Part::Checks(checks) => checks.draw(canvas, setup, field),
            Part::Color {
                swatch, strength, ..
            } => {
                let (place, number) = Self::color_places(field, look, strength.is_some());
                swatch.draw(canvas, text, look, place);
                if let Some((field, spec)) = strength {
                    field.draw(canvas, text, look, spec, number);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{NONE, SHIFT, click, look_and_text};
    use super::super::{Key, ToolButton, ToolHost};
    use super::*;

    /// Fixed (test): the control the fields are placed in.
    const ROOM: Rect = Rect::new(20, 40, 600, 32);

    fn text_of(words: &str) -> EntryValue {
        EntryValue::Text(words.to_owned())
    }

    fn list(least: usize, most: usize) -> ValueSpec {
        ValueSpec::List(ListSpec {
            entry: EntrySpec::Text { bytes: 64 },
            least,
            most,
            add: "Add",
        })
    }

    /// The field of `spec`, measured, and its rectangle.
    fn placed(spec: ValueSpec, none: Option<&'static str>, setup: (&Text, &Look)) -> ValueField {
        let mut field = ValueField::new(spec, none);
        field.width(setup, 200);
        field
    }

    /// Presses and lets go at `point`; what the two meant.
    fn press(field: &mut ValueField, point: (f32, f32), setup: (&Text, &Look)) -> Vec<ValueIntent> {
        click(point)
            .into_iter()
            .map(|event| field.event(event, ROOM, setup))
            .filter(|meant| *meant != ValueIntent::None)
            .collect()
    }

    /// The parts of `field` Tab reaches that play, by their numbers.
    fn played_parts(field: &ValueField, look: &Look) -> Vec<usize> {
        let mut played = Vec::new();
        field.stops(ROOM, look, &mut |part, _, _, plays| {
            if plays {
                played.push(part);
            }
        });
        played
    }

    /// The part `wanted` of `field`: what it is and where it lies.
    fn part_at(field: &ValueField, wanted: usize, look: &Look) -> Option<(StopRole, Rect)> {
        let mut found = None;
        field.stops(ROOM, look, &mut |part, role, place, _| {
            if part == wanted {
                found = Some((role, place));
            }
        });
        found
    }

    /// The middle of the button `from_end` places before the last of the line `line` of a list.
    fn line_button(line: i64, from_end: i64, look: &Look) -> (f32, f32) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Row);
        let step = side + look.gap / HALVES;
        let top = ROOM.y + line * (look.control + look.gap / HALVES);
        Rect::new(
            ROOM.right() - side - from_end * step,
            top,
            side,
            look.control,
        )
        .middle()
    }

    /// A list is reordered, cut and filled by its buttons, within its least and its most. Fault
    /// caught: a list only read, or one the window takes past its bounds.
    #[test]
    fn a_list_is_added_to_reordered_and_cut_within_its_bounds() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let mut field = placed(list(1, 3), None, setup);
        field.set(&FieldValue::List(vec![text_of("a"), text_of("b")]));
        let two = field.height(&look);
        // The second goes up; the first cannot.
        assert_eq!(press(&mut field, line_button(1, 2, &look), setup).len(), 1);
        let swapped = FieldValue::List(vec![text_of("b"), text_of("a")]);
        assert_eq!(field.value(), swapped);
        assert!(press(&mut field, line_button(0, 2, &look), setup).is_empty());
        assert!(press(&mut field, line_button(1, 1, &look), setup).is_empty());
        // Added: the new line is typed at once, and is a value once it is.
        let add = (ROOM.x as f32 + 8.0, line_button(2, 0, &look).1);
        assert!(field.typed_at(ROOM, &look, add));
        assert!(press(&mut field, add, setup).is_empty());
        assert!(field.is_editing() && field.lines() == 3 && field.height(&look) > two);
        assert_eq!(field.value(), swapped, "an empty line holds nothing");
        field.event(Event::Text("c"), ROOM, setup);
        let kept = field.event(Event::Key(Key::Enter, NONE), ROOM, setup);
        assert_eq!(kept, ValueIntent::Changed);
        let three = FieldValue::List(vec![text_of("b"), text_of("a"), text_of("c")]);
        assert_eq!(field.value(), three);
        // At its most, nothing more is added.
        let add = (add.0, line_button(3, 0, &look).1);
        assert!(press(&mut field, add, setup).is_empty() && field.lines() == 3);
        // Removed down to its least.
        for left in [2, 1] {
            assert_eq!(press(&mut field, line_button(0, 0, &look), setup).len(), 1);
            assert_eq!(field.lines(), left);
        }
        assert!(press(&mut field, line_button(0, 0, &look), setup).is_empty());
        assert_eq!(field.value(), FieldValue::List(vec![text_of("c")]));
        // A value longer than the room of a field comes back whole.
        let long = FieldValue::List(vec![text_of(&"a".repeat(99)), text_of("b")]);
        field.set(&long);
        assert_eq!(field.value(), long);
        // Greyed, nothing plays.
        field.set_disabled(true);
        assert!(played_parts(&field, &look).is_empty());
        assert!(press(&mut field, add, setup).is_empty());
    }

    /// A line added and given up goes; Tab walks the field and the buttons of each line, then the
    /// button that adds one. Fault caught: a button Tab passes over.
    #[test]
    fn a_line_given_up_goes_and_tab_walks_the_lines_and_their_buttons() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let mut field = placed(list(0, 9), None, setup);
        let add = (ROOM.x as f32 + 8.0, line_button(0, 0, &look).1);
        press(&mut field, add, setup);
        assert!(field.is_editing());
        let given_up = field.event(Event::Key(Key::Escape, NONE), ROOM, setup);
        assert_eq!((given_up, field.lines()), (ValueIntent::None, 0));
        field.set(&FieldValue::List(vec![text_of("a"), text_of("b")]));
        // Each line: its field, then what of its buttons plays; the button that adds one last.
        let fields = [part_of(0), part_of(4)];
        let played = [fields[0], 3, 4, fields[1], 6, 8, ADD_PART];
        assert_eq!(played_parts(&field, &look), played);
        for (part, other) in [(fields[0], fields[1]), (fields[1], fields[0])] {
            field.start_part(part, &look);
            assert_eq!(field.edited_part(), Some(part), "not {other}");
            field.event(Event::Key(Key::Enter, SHIFT), ROOM, setup);
            assert_eq!(field.edited_part(), None);
        }
        // A button is not typed in.
        field.start_part(3, &look);
        assert!(!field.is_editing());
    }

    /// The values known are picked by their boxes, their order kept, within the least and the most.
    #[test]
    fn known_values_are_picked_by_their_boxes() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let names = ["metal", "vulkan", "web"].map(str::to_owned).to_vec();
        let mut field = placed(ValueSpec::Checks(names, (1, 2)), None, setup);
        field.set(&FieldValue::Picked(vec![2]));
        let at = |line| (ROOM.x as f32 + 4.0, line_button(line, 0, &look).1);
        assert!(
            press(&mut field, at(2), setup).is_empty(),
            "one is the least"
        );
        assert_eq!(press(&mut field, at(0), setup), [ValueIntent::Changed]);
        assert_eq!(field.value(), FieldValue::Picked(vec![2, 0]));
        assert!(
            press(&mut field, at(1), setup).is_empty(),
            "two is the most"
        );
        assert_eq!(press(&mut field, at(2), setup), [ValueIntent::Changed]);
        assert_eq!(field.value(), FieldValue::Picked(vec![0]));
    }

    /// A value that may be absent: its box takes it away and gives it back, typed at once; given
    /// up, it is absent still. Fault caught: a value invented by a box unticked then left.
    #[test]
    fn a_value_that_may_be_absent_is_taken_away_and_given_back_by_its_box() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let number = NumberSpec::new(1.0, 0).within(2.0, 9.0);
        let entry = ValueSpec::Entry(EntrySpec::Number(number));
        let mut field = placed(entry, Some("None"), setup);
        field.set(&FieldValue::Absent);
        assert_eq!(played_parts(&field, &look), [NONE_PART], "its box alone");
        let none = (ROOM.x as f32 + 4.0, ROOM.middle().1);
        assert!(press(&mut field, none, setup).is_empty() && field.is_editing());
        field.event(Event::Key(Key::Escape, NONE), ROOM, setup);
        assert_eq!(field.value(), FieldValue::Absent, "given up");
        press(&mut field, none, setup);
        field.event(Event::Text("5"), ROOM, setup);
        let kept = field.event(Event::Key(Key::Enter, NONE), ROOM, setup);
        let five = FieldValue::One(EntryValue::Number(5.0));
        assert_eq!((kept, field.value()), (ValueIntent::Changed, five));
        assert_eq!(press(&mut field, none, setup), [ValueIntent::Changed]);
        assert_eq!(field.value(), FieldValue::Absent);
        // The digits of a rate: a letter is refused as it is typed, a fraction kept.
        let digits = EntrySpec::Digits {
            bytes: 32,
            unit: "Hz",
        };
        let mut rate = placed(ValueSpec::Entry(digits), None, setup);
        rate.set(&FieldValue::One(text_of("60")));
        rate.start_first(&look);
        rate.event(Event::Text("24000/1001"), ROOM, setup);
        rate.event(Event::Text("x"), ROOM, setup);
        rate.event(Event::Key(Key::Enter, NONE), ROOM, setup);
        assert_eq!(rate.value(), FieldValue::One(text_of("24000/1001")));
    }

    /// A color keeps its exact parts until it is changed; a light changes its strength without its
    /// color, and its color without its strength.
    #[test]
    fn a_light_keeps_its_color_when_its_strength_changes() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let strength = NumberSpec::new(0.01, 3).within(0.0, 100.0);
        let mut field = placed(ValueSpec::Light(strength), None, setup);
        field.set(&FieldValue::Color([4.0, 2.0, 1.0]));
        assert_eq!(field.value(), FieldValue::Color([4.0, 2.0, 1.0]));
        field.start_first(&look);
        field.event(Event::Text("8"), ROOM, setup);
        let meant = field.event(Event::Key(Key::Enter, NONE), ROOM, setup);
        assert_eq!(meant, ValueIntent::Changed);
        assert_eq!(field.value(), FieldValue::Color([8.0, 4.0, 2.0]));
        if let Some(swatch) = field.color_field() {
            swatch.set(rgb(u8::MAX, 0, 0));
        }
        field.take_color();
        assert_eq!(field.value(), FieldValue::Color([8.0, 0.0, 0.0]));
        // A darker color keeps its strength; the number validated as it was changes nothing.
        if let Some(swatch) = field.color_field() {
            swatch.set(rgb(90, 0, 0));
        }
        field.take_color();
        let dark = field.value();
        field.start_first(&look);
        let meant = field.event(Event::Key(Key::Enter, NONE), ROOM, setup);
        assert_eq!((meant, field.value()), (ValueIntent::None, dark));
        // A light put out is lit by the color picked.
        field.set(&FieldValue::Color([0.0; RGB_CHANNELS]));
        if let Some(swatch) = field.color_field() {
            swatch.set(rgb(0, u8::MAX, 0));
        }
        field.take_color();
        assert_eq!(field.value(), FieldValue::Color([0.0, 1.0, 0.0]));
        // As the screen takes it, a color is its bytes.
        let mut plain = placed(ValueSpec::Color, None, setup);
        plain.set(&FieldValue::Color([1.0, 0.0, 1.0]));
        assert_eq!(
            plain.color_field().map(|swatch| swatch.color()),
            Some(rgb(u8::MAX, 0, u8::MAX))
        );
    }

    /// Every part of a value is reached, and a press where it says it lies plays it: the box
    /// « none », the boxes to check, the swatch, the strength. Fault caught: a part Tab stops on
    /// that Space does not play.
    #[test]
    fn a_press_where_a_part_says_it_lies_plays_it() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let names = ["metal", "vulkan"].map(str::to_owned).to_vec();
        let mut checks = placed(ValueSpec::Checks(names, (0, 2)), Some("None"), setup);
        checks.set(&FieldValue::Picked(vec![]));
        assert_eq!(played_parts(&checks, &look), [NONE_PART, 1, 2]);
        let Some((StopRole::Check, second)) = part_at(&checks, 2, &look) else {
            panic!("a box to check");
        };
        assert_eq!(
            press(&mut checks, second.middle(), setup),
            [ValueIntent::Changed]
        );
        assert_eq!(checks.value(), FieldValue::Picked(vec![1]));
        assert_eq!(checks.part_said(2), ("vulkan", "true".to_owned()));
        let Some((_, none)) = part_at(&checks, NONE_PART, &look) else {
            panic!("its box");
        };
        press(&mut checks, none.middle(), setup);
        assert_eq!(checks.value(), FieldValue::Absent);
        assert_eq!(checks.part_said(NONE_PART), ("None", "true".to_owned()));
        let strength = NumberSpec::new(0.01, 3).within(0.0, 100.0);
        let mut light = placed(ValueSpec::Light(strength), None, setup);
        light.set(&FieldValue::Color([4.0, 2.0, 1.0]));
        let (swatch, number) = (part_of(SWATCH), part_of(STRENGTH));
        assert_eq!(played_parts(&light, &look), [swatch, number]);
        let Some((StopRole::Swatch, place)) = part_at(&light, swatch, &look) else {
            panic!("a swatch");
        };
        assert_eq!(
            press(&mut light, place.middle(), setup),
            [ValueIntent::Color(ColorIntent::Opened)]
        );
        light.start_part(number, &look);
        assert_eq!(light.edited_part(), Some(number));
        assert_eq!(light.part_said(number), ("", "4".to_owned()));
    }

    /// The color a picker opened with, kept or taken again, is the value given, whole. Fault
    /// caught: a value rounded to the bytes of its swatch by a picker opened and shut.
    #[test]
    fn a_color_taken_again_is_the_value_given() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let given = [0.055, 0.063, 0.078];
        let strength = NumberSpec::new(0.01, 3).within(0.0, 100.0);
        for spec in [ValueSpec::Color, ValueSpec::Light(strength)] {
            let mut field = placed(spec, None, setup);
            field.set(&FieldValue::Color(given));
            let shown = field.color_field().map(|swatch| swatch.color());
            for color in [Some(rgb(9, 200, 7)), shown] {
                if let (Some(swatch), Some(color)) = (field.color_field(), color) {
                    swatch.set(color);
                }
                field.take_color();
            }
            assert_eq!(field.value(), FieldValue::Color(given));
        }
    }

    /// A list that may be absent, given back by its box, is a value at once, whatever is typed
    /// next. Fault caught: the box unticked, and nothing told to the caller.
    #[test]
    fn a_list_that_may_be_absent_is_a_value_once_its_box_is_unticked() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let mut field = placed(list(0, 9), Some("None"), setup);
        let kept = FieldValue::List(vec![text_of("a")]);
        field.set(&kept);
        let none = (ROOM.x as f32 + 4.0, line_button(0, 0, &look).1);
        assert_eq!(press(&mut field, none, setup), [ValueIntent::Changed]);
        assert_eq!(field.value(), FieldValue::Absent);
        assert_eq!(press(&mut field, none, setup), [ValueIntent::Changed]);
        assert_eq!(field.value(), kept);
    }

    /// The numbers of a list walked by Tab keep every decimal. Fault caught: a number validated
    /// untouched rounded to the decimals its field writes.
    #[test]
    fn a_number_validated_untouched_keeps_its_decimals() {
        let (look, text) = look_and_text();
        let setup = (&text, &look);
        let entry = EntrySpec::Number(NumberSpec {
            exact_typing: true,
            ..NumberSpec::new(0.01, 3).within(-1.0, 1.0)
        });
        let spec = ValueSpec::List(ListSpec {
            entry,
            least: 3,
            most: 3,
            add: "Add",
        });
        let mut field = placed(spec, None, setup);
        let given = [0.267_261, 0.534_522, 0.801_784].map(EntryValue::Number);
        field.set(&FieldValue::List(given.to_vec()));
        field.start_first(&look);
        let left = field.event(Event::FocusLost, ROOM, setup);
        assert_eq!(left, ValueIntent::None);
        assert_eq!(field.value(), FieldValue::List(given.to_vec()));
    }
}
