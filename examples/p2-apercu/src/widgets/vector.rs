//! The field of a vector: its values side by side in equal columns, a gap between them, each the
//! letter of its axis (muted, for who does not see the color) then the field of a number with the
//! band of its axis on its start edge (x red, y green, z blue). A link, when asked, keeps the
//! proportions: one value changed, the others follow by the same ratio. Tab validates a value and
//! types the next.
//!
//! In a line of property ([`VectorField::event_line`], [`VectorField::draw_line`]) the name of the
//! line is a button with a chevron that unfolds it: the values leave the line and a line per axis
//! comes under it, its letter for its name, its value the whole width, then its padlock (when the
//! axes can be held: an axis held is faded and nothing moves it) and its own button of the
//! default. The column of actions at the end of the line holds the link and the button that puts
//! back the defaults, always drawn, played only while a value differs from its default.

use super::property::{PropertyLine, ResetButton};
use super::{
    ButtonState, Cursor, Event, Intent, Key, Look, NumberField, NumberSpec, Rect, ToolButton,
    ToolHost,
};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::Text;

/// Fixed (format): the letters of the axes.
const LETTERS: [&str; 3] = ["X", "Y", "Z"];

/// Fixed (format): the axes of a vector.
const AXES: usize = 3;

/// What a field of a vector means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VectorIntent {
    /// Nothing to do.
    None,
    /// The value of the axis at the index changed as its field says (the others followed if the
    /// proportions are kept: read them from [`VectorField::values`]).
    Axis(usize, Intent),
    /// The link turned: whether the proportions are kept.
    Locked(bool),
    /// Values are put back to their defaults (all of the line, or one axis): read them from
    /// [`VectorField::values`]. One step of undo of its own.
    Reset,
    /// The line unfolded into a line per axis, or folded back: its height changed
    /// ([`VectorField::height`]).
    Unfolded(bool),
    /// The axis at the index is held (nothing moves it any more), or let go.
    Held(usize, bool),
}

/// Where the parts of the field lie.
#[derive(Clone, Copy, Debug)]
struct Parts {
    /// The name of the line, which folds it (in a line only).
    fold: Option<Rect>,
    /// Whether each value writes the letter of its axis before its field (folded).
    letters: bool,
    /// The value of each axis: its letter and its field, or its field alone.
    fields: [Rect; AXES],
    /// The link of the proportions, if the field has one.
    lock: Option<Rect>,
    /// The button that puts back the defaults of the line (in a line only).
    reset: Option<Rect>,
    /// The padlock of each axis, on its own line (unfolded, when the axes can be held).
    holds: [Option<Rect>; AXES],
    /// The button of the default of each axis, on its own line (unfolded).
    resets: [Option<Rect>; AXES],
    /// The host of the buttons: as large as a control in a line, smaller in a row.
    host: ToolHost,
}

/// The state of the field of a vector of three values, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct VectorField {
    /// The fields of the values.
    fields: [NumberField; AXES],
    /// Whether the proportions are kept.
    pub(crate) locked: bool,
    /// The link, if the field has one.
    lock: Option<ButtonState>,
    /// The values at the start of the gesture or the typing on an axis while the proportions
    /// are kept: what the other axes follow, until it ends.
    base: Option<[f64; AXES]>,
    /// The defaults the buttons of the defaults put back, if any.
    defaults: Option<[f64; AXES]>,
    /// The button that puts back the defaults of the line.
    reset: ResetButton,
    /// Whether the line shows a line per axis.
    unfolded: bool,
    /// The press on the name of the line, which folds it.
    fold: ButtonState,
    /// The axes held: nothing moves them.
    held: [bool; AXES],
    /// The padlock of each axis, if the axes can be held.
    holds: Option<[ButtonState; AXES]>,
    /// The button of the default of each axis.
    resets: [ResetButton; AXES],
    /// Whether it is greyed: it takes nothing ([`Self::grey`]).
    greyed: bool,
}

impl VectorField {
    /// A field showing `values`, with a link if `with_lock`. Off the images: it allocates the
    /// storage of its fields.
    pub(crate) fn new(values: [f64; AXES], with_lock: bool) -> Self {
        Self {
            fields: values.map(NumberField::new),
            locked: false,
            lock: with_lock.then(ButtonState::default),
            base: None,
            defaults: None,
            reset: ResetButton::default(),
            unfolded: false,
            fold: ButtonState::default(),
            held: [false; AXES],
            holds: None,
            resets: [ResetButton::default(); AXES],
            greyed: false,
        }
    }

    /// The same, `defaults` put back by the buttons of the defaults.
    pub(crate) fn with_defaults(self, defaults: [f64; AXES]) -> Self {
        Self {
            defaults: Some(defaults),
            ..self
        }
    }

    /// The same, each axis with a padlock on its own line, once unfolded, that holds it.
    pub(crate) fn with_holds(self) -> Self {
        Self {
            holds: Some([ButtonState::default(); AXES]),
            ..self
        }
    }

    /// The height of the field in a line of `row` pixels: the line, and when unfolded the line of
    /// each axis under it, a gap between two.
    pub(crate) fn height(&self, look: &Look, row: i64) -> i64 {
        if self.unfolded {
            let lines = AXES as i64 + 1;
            lines * row + (lines - 1) * look.gap
        } else {
            row
        }
    }

    /// The axes held: the tests read them.
    #[cfg(test)]
    pub(crate) fn held(&self) -> [bool; AXES] {
        self.held
    }

    /// Holds the axis `axis` or lets it go (from the caller: an undo, another view).
    pub(crate) fn set_held(&mut self, axis: usize, held: bool) {
        if let Some(kept) = self.held.get_mut(axis) {
            *kept = held;
        }
        self.sync();
    }

    /// Whether the value of `axis` differs from its default (none without defaults), the field
    /// played.
    fn moved(&self, axis: usize) -> bool {
        self.defaults
            .is_some_and(|defaults| self.fields[axis].value() != defaults[axis])
    }

    /// Whether the button of the default of `axis` plays: its value moved and it is not held.
    fn resettable(&self, axis: usize) -> bool {
        self.moved(axis) && !self.held[axis]
    }

    /// Whether the button of the defaults of the line plays: an axis moved, held or not (a held
    /// axis stays where it is when it plays).
    fn differs(&self) -> bool {
        (0..AXES).any(|axis| self.moved(axis))
    }

    /// Gives each value the state its held axis makes: an axis held cannot be played, nor any
    /// while it is greyed.
    fn sync(&mut self) {
        for (field, held) in self.fields.iter_mut().zip(self.held) {
            field.disabled = held || self.greyed;
        }
    }

    /// The column of each value side by side in `rect`, a gap between two: its letter and its
    /// field.
    fn columns(look: &Look, rect: Rect) -> [Rect; AXES] {
        let axes = AXES as i64;
        let width = (rect.w - (axes - 1) * look.gap) / axes;
        std::array::from_fn(|index| {
            Rect::new(
                rect.x + index as i64 * (width + look.gap),
                rect.y,
                width,
                rect.h,
            )
        })
    }

    /// The parts folded in `rect`: the values with their letters, the link at `lock` if any.
    fn folded(look: &Look, rect: Rect, lock: Option<Rect>, host: ToolHost) -> Parts {
        Parts {
            fold: None,
            letters: true,
            fields: Self::columns(look, rect),
            lock,
            reset: None,
            holds: [None; AXES],
            resets: [None; AXES],
            host,
        }
    }

    /// The parts in the line `line`: its name folds it; the link in the column of actions before
    /// the button of the defaults, which is last. Unfolded, the value of each axis takes the
    /// control of its own line under it, its padlock and its button of the default at its end.
    fn line_parts(&self, look: &Look, line: &PropertyLine) -> Parts {
        let last = (look.line_actions - 1).max(0);
        let lock = self.lock.map(|_| line.action(look, (last - 1).max(0)));
        let mut parts = Self::folded(look, line.control, lock, ToolHost::Header);
        parts.fold = Some(line.label);
        parts.reset = Some(line.action(look, last));
        if self.unfolded {
            // The line of each axis names it: its value writes no letter.
            parts.letters = false;
            for axis in 0..AXES {
                let below = line.below(look, axis as i64 + 1);
                parts.fields[axis] = below.control;
                parts.holds[axis] = self.holds.map(|_| below.action(look, (last - 1).max(0)));
                parts.resets[axis] = Some(below.action(look, last));
            }
        }
        parts
    }

    /// The parts in `rect`, out of a line: the values, and the link at the end.
    fn parts(&self, look: &Look, rect: Rect) -> Parts {
        let lock = self.lock.map(|_| rect.square_at_end(look.control_inline));
        let room = lock.map_or(rect.w, |lock| rect.w - lock.w - look.gap);
        Self::folded(
            look,
            Rect::new(rect.x, rect.y, room, rect.h),
            lock,
            ToolHost::Row,
        )
    }

    /// What the pointer looks like over `point` in the line `line`: the hand over the name that
    /// folds it, over the link, the padlocks and the buttons of the defaults (not allowed while
    /// one cannot play), the arrow elsewhere; over a value, ask its field, framed as its field
    /// frames it, each value of `spec`.
    pub(crate) fn cursor_line(
        &self,
        look: &Look,
        (line, spec): (&PropertyLine, &NumberSpec),
        point: (f32, f32),
    ) -> Cursor {
        let parts = self.line_parts(look, line);
        let over = |rect: Option<Rect>| rect.is_some_and(|rect| rect.contains(point));
        if over(parts.reset) {
            return Cursor::hand(!self.differs());
        }
        if over(parts.lock) {
            return Cursor::Pointer;
        }
        for axis in 0..AXES {
            if over(parts.resets[axis]) {
                return Cursor::hand(!self.resettable(axis));
            }
            if over(parts.holds[axis]) {
                return Cursor::Pointer;
            }
        }
        if over(parts.fold) {
            return Cursor::Pointer;
        }
        // Over a value, its field says; over the letter before it, the arrow.
        (0..AXES)
            .find(|axis| {
                Self::axis_spec(spec, look, (parts.letters, *axis))
                    .framed(look, parts.fields[*axis])
                    .contains(point)
            })
            .map_or(Cursor::Default, |axis| self.fields[axis].cursor())
    }

    /// Where the value of `axis` lies in the line `line`: in the line folded, on the line of the
    /// axis unfolded.
    pub(crate) fn axis_in_line(&self, look: &Look, line: &PropertyLine, axis: usize) -> Rect {
        self.line_parts(look, line).fields[axis.min(AXES - 1)]
    }

    /// Which of its buttons show as under the pointer, a bit each: what its caller draws again
    /// when it changes.
    pub(crate) fn lit(&self) -> u16 {
        let holds = self.holds.unwrap_or_default();
        [
            self.fold.lit(),
            self.lock.is_some_and(|lock| lock.lit()),
            self.reset.lit(),
        ]
        .into_iter()
        .chain(holds.iter().map(ButtonState::lit))
        .chain(self.resets.iter().map(ResetButton::lit))
        .fold(0, |bits, lit| bits << 1 | u16::from(lit))
    }

    /// The values shown.
    pub(crate) fn values(&self) -> [f64; AXES] {
        self.fields.each_ref().map(NumberField::value)
    }

    /// Shows `values` (from the caller), in the fields not being used.
    pub(crate) fn set(&mut self, values: [f64; AXES]) {
        for (field, value) in self.fields.iter_mut().zip(values) {
            field.set(value);
        }
    }

    /// Gives up the gesture under way in its values (a drag, a run of keys), a value typed kept as
    /// it is typed: each shows the value it started from, the others following it as they were.
    /// Whether one was.
    pub(crate) fn give_up_gesture(&mut self) -> bool {
        let mut under_way = false;
        for field in &mut self.fields {
            under_way |= field.give_up_gesture();
        }
        if under_way && let Some(base) = self.base.take() {
            self.set(base);
        }
        under_way
    }

    /// Whether it is greyed ([`Self::grey`]).
    pub(crate) fn is_greyed(&self) -> bool {
        self.greyed
    }

    /// Greys it, or plays it again (`greyed`): greyed, it takes nothing, a value typed kept as it
    /// is typed until it plays again ([`super::TextField`]).
    pub(crate) fn grey(&mut self, greyed: bool) {
        if self.greyed != greyed {
            self.greyed = greyed;
            self.sync();
        }
    }

    /// The axis whose value is being typed, if any.
    pub(crate) fn editing(&self) -> Option<usize> {
        self.fields.iter().position(NumberField::is_editing)
    }

    /// Begins the typing of its first axis (its last with `last`), all its value selected, each
    /// value of `spec`: the field reached by Tab from the field before it (by Shift and Tab from
    /// the one after it).
    pub(crate) fn start_typing(&mut self, last: bool, spec: &NumberSpec, look: &Look) {
        let axis = if last { AXES - 1 } else { 0 };
        // Folded, the values write their letters; unfolded, the line of each axis names it.
        let axis_spec = Self::axis_spec(spec, look, (!self.unfolded, axis));
        if let Some(field) = self.fields.get_mut(axis) {
            field.start_typing(&axis_spec, look);
        }
    }

    /// `spec` as the value of the axis `axis`: the band of its color, and its letter written before
    /// its field when `letters` (none on the line of its own, which names it).
    fn axis_spec(spec: &NumberSpec, look: &Look, (letters, axis): (bool, usize)) -> NumberSpec {
        let letter = if letters { LETTERS[axis] } else { "" };
        spec.axis(look.axes[axis]).letter(letter)
    }

    /// Takes `event` for the field alone at `rect`, each value of `spec` (its axis set here): the
    /// tests play it so; the panels play it in its line ([`Self::event_line`]).
    #[cfg(test)]
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
        text: &Text,
    ) -> VectorIntent {
        let parts = self.parts(look, rect);
        self.play(event, &parts, spec, (look, text))
    }

    /// Takes `event` for the field in the line `line`, each value of `spec` (its axis set here):
    /// its name, its values, and the buttons of its column of actions and of the lines of its
    /// axes once unfolded.
    pub(crate) fn event_line(
        &mut self,
        event: Event<'_>,
        line: &PropertyLine,
        spec: &NumberSpec,
        (look, text): (&Look, &Text),
    ) -> VectorIntent {
        let parts = self.line_parts(look, line);
        self.play(event, &parts, spec, (look, text))
    }

    /// Takes a pointer `event` for the buttons at `parts`: what a press on one means, if any.
    fn press(&mut self, event: Event<'_>, parts: &Parts) -> Option<VectorIntent> {
        let differs = self.differs();
        if let Some(rect) = parts.reset
            && self.reset.event(event, rect, differs) == Intent::Pressed
        {
            if let Some(defaults) = self.defaults {
                for (axis, field) in self.fields.iter_mut().enumerate() {
                    if !self.held[axis] {
                        field.set(defaults[axis]);
                    }
                }
            }
            self.base = None;
            return Some(VectorIntent::Reset);
        }
        for axis in 0..AXES {
            let resettable = self.resettable(axis);
            if let (Some(rect), Some(defaults)) = (parts.resets[axis], self.defaults)
                && self.resets[axis].event(event, rect, resettable) == Intent::Pressed
            {
                self.fields[axis].set(defaults[axis]);
                self.base = None;
                return Some(VectorIntent::Reset);
            }
            if let (Some(holds), Some(rect)) = (self.holds.as_mut(), parts.holds[axis])
                && holds[axis].event(event, rect) == Intent::Pressed
            {
                self.held[axis] = !self.held[axis];
                // Its value typed, now held, is given up: held, it would keep it greyed.
                if self.held[axis] {
                    self.fields[axis].give_up();
                }
                self.base = None;
                self.sync();
                return Some(VectorIntent::Held(axis, self.held[axis]));
            }
        }
        if let (Some(state), Some(rect)) = (self.lock.as_mut(), parts.lock)
            && state.event(event, rect) == Intent::Pressed
        {
            self.locked = !self.locked;
            self.base = None;
            return Some(VectorIntent::Locked(self.locked));
        }
        if let Some(rect) = parts.fold
            && self.fold.event(event, rect) == Intent::Pressed
        {
            self.unfolded = !self.unfolded;
            // The buttons of the lines of the axes come and go: none stays lit from before.
            self.holds = self
                .holds
                .map(|holds| holds.map(|_| ButtonState::default()));
            self.resets = [ResetButton::default(); AXES];
            self.sync();
            return Some(VectorIntent::Unfolded(self.unfolded));
        }
        None
    }

    /// Takes `event` for the parts at `parts`.
    fn play(
        &mut self,
        event: Event<'_>,
        parts: &Parts,
        spec: &NumberSpec,
        (look, text): (&Look, &Text),
    ) -> VectorIntent {
        if self.greyed {
            return VectorIntent::None;
        }
        if event.is_pointer()
            && let Some(intent) = self.press(event, parts)
        {
            return intent;
        }
        let before = self.values();
        // Tab goes from one axis to the next, Shift and Tab to the one before; past the ends, the
        // focus leaves the field, for the caller to move.
        let tabbed = match event {
            Event::Key(Key::Tab, mods) => self.editing().and_then(|axis| {
                if mods.shift {
                    axis.checked_sub(1)
                } else {
                    Some(axis + 1).filter(|next| *next < self.fields.len())
                }
            }),
            _ => None,
        };
        let mut meant = VectorIntent::None;
        for (axis, (field, field_rect)) in self.fields.iter_mut().zip(parts.fields).enumerate() {
            let axis_spec = Self::axis_spec(spec, look, (parts.letters, axis));
            let intent = field.event(event, field_rect, &axis_spec, look, text);
            if intent != Intent::None && meant == VectorIntent::None {
                meant = VectorIntent::Axis(axis, intent);
            }
        }
        if let (true, VectorIntent::Axis(axis, intent)) = (self.locked, meant) {
            self.follow((axis, intent), before, spec);
        }
        // The next axis is typed once the others have followed: typed, it would take no value.
        if let Some(next) = tabbed
            && self.editing().is_none()
        {
            self.fields[next]
                .start_typing(&Self::axis_spec(spec, look, (parts.letters, next)), look);
        }
        meant
    }

    /// The proportions kept: the other axes follow what `intent` did to `axis`, `before` the
    /// values when the event came.
    fn follow(&mut self, (axis, intent): (usize, Intent), before: [f64; AXES], spec: &NumberSpec) {
        // The others follow the values at the start of the gesture or of the typing, never the
        // last step: no rounding piles up, a value passing by zero loses nothing, and Escape puts
        // them back. An axis held follows nothing.
        let base = *self.base.get_or_insert(before);
        let scaled = |other: usize, value: f64| {
            if base[axis] == 0.0 {
                base[other]
            } else {
                spec.constrain(base[other] * value / base[axis])
            }
        };
        let follow = match intent {
            Intent::Changed(value) | Intent::Committed(value) => Some(value),
            Intent::Cancelled(_) => None,
            _ => return,
        };
        let held = self.held;
        for (other, field) in self.fields.iter_mut().enumerate() {
            if other != axis && !held[other] {
                field.set(follow.map_or(base[other], |value| scaled(other, value)));
            }
        }
        if !matches!(intent, Intent::Changed(_)) {
            self.base = None;
        }
    }

    /// Draws the field at `rect`, each value of `spec` (its axis set here).
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        spec: &NumberSpec,
        rect: Rect,
    ) {
        let parts = self.parts(look, rect);
        self.paint(canvas, (text, look), spec, &parts);
    }

    /// Draws the field in the line `line`, each value of `spec` (its axis set here): its name
    /// `name` with the chevron that unfolds it, its values, the link and the button of the
    /// defaults in its column of actions; unfolded, the line of each axis under it.
    pub(crate) fn draw_line(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (name, spec): (&str, &NumberSpec),
        line: &PropertyLine,
    ) {
        line.draw_fold_label(canvas, (text, look), name, self.unfolded);
        if self.unfolded {
            for (rows, letter) in (1..).zip(LETTERS) {
                line.below(look, rows)
                    .draw_label(canvas, text, look, letter, None);
            }
        }
        let parts = self.line_parts(look, line);
        self.paint(canvas, (text, look), spec, &parts);
    }

    /// Draws the parts at `parts`.
    fn paint(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        spec: &NumberSpec,
        parts: &Parts,
    ) {
        for (axis, field) in self.fields.iter_mut().enumerate() {
            field.draw(
                canvas,
                text,
                look,
                &Self::axis_spec(spec, look, (parts.letters, axis)),
                parts.fields[axis],
            );
        }
        if let (Some(state), Some(rect)) = (self.lock.as_ref(), parts.lock) {
            let icon = if self.locked {
                Icon::Link
            } else {
                Icon::LinkOff
            };
            ToolButton::draw_kept(
                canvas,
                (text, look),
                (parts.host, icon),
                (rect.x, rect.y),
                state,
                (self.locked, false, None),
            );
        }
        if let Some(rect) = parts.reset {
            self.reset
                .draw_kept(canvas, (text, look), rect, self.differs());
        }
        for axis in 0..AXES {
            if let (Some(holds), Some(rect)) = (self.holds.as_ref(), parts.holds[axis]) {
                let held = self.held[axis];
                let icon = if held {
                    Icon::Padlock
                } else {
                    Icon::PadlockOpen
                };
                ToolButton::draw_kept(
                    canvas,
                    (text, look),
                    (parts.host, icon),
                    (rect.x, rect.y),
                    &holds[axis],
                    (held, false, None),
                );
            }
            if let Some(rect) = parts.resets[axis] {
                self.resets[axis].draw_kept(canvas, (text, look), rect, self.resettable(axis));
            }
        }
    }
}
