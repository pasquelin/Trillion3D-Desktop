//! The two columns that show the world as data: the list of its entities (left), one row each, its
//! number and its colour, which scrolls under the wheel and where a click chooses an entity; and the
//! fiche of the entity chosen (right), its components and their values read in the ECS by its
//! handle, written again twice a second.
//!
//! Their layouts are pure functions of their area and the density, which the tests call without a
//! window. Both are painted into the layer the images are copied from, again only when what they
//! show changed; their texts are written in rooms reserved once.

use std::fmt::Write as _;

use t3dd_ecs::EntityHandle;

use crate::canvas::Canvas;
use crate::panel::Rect;
use crate::swarm::{self, EntityValues, Swarm, Tint};
use crate::text::{Style, Text};
use crate::theme;

/// The side of the square of a colour, in points.
const SWATCH_POINTS: f64 = 10.0;

/// The width of the bar that says where the list is scrolled, in points.
const SCROLL_BAR_POINTS: f64 = 3.0;

/// The rows the list holds at most: a column taller shows this many.
const MAX_ROWS: usize = 256;

/// The rows a line of the wheel scrolls.
const WHEEL_ROWS: f32 = 3.0;

/// The room reserved for a text, in bytes.
const TEXT_BYTES: usize = 64;

/// What the list says of an entity before its number.
const ROW_WORD: &str = "Entity";

/// The pixels of `points` points at `scale`, at least one.
fn to_pixels(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

/// The list of the entities of the world.
pub(crate) struct EntityList {
    /// Where it goes, under its title, and the density; `None` when its column is hidden.
    area: Option<Rect>,
    scale: f64,
    /// The rank of the first row shown.
    first: usize,
    /// The rows read from the world: their entity and colour, and their count.
    rows: [(EntityHandle, Tint); MAX_ROWS],
    count: usize,
    /// The text of a row, in its room.
    text: String,
    /// What it was painted for: its area, its first row, the entity chosen, the entities and the
    /// edits of the world.
    painted: Option<(Rect, usize, Option<EntityHandle>, u64, u64)>,
}

impl EntityList {
    /// A list not placed yet.
    pub(crate) fn new() -> Self {
        Self {
            area: None,
            scale: 1.0,
            first: 0,
            rows: [(EntityHandle::DANGLING, Tint::default()); MAX_ROWS],
            count: 0,
            text: String::with_capacity(TEXT_BYTES),
            painted: None,
        }
    }

    /// Places the list in `area`, or hides it (`None`), at `scale` pixels to the point.
    pub(crate) fn place(&mut self, area: Option<Rect>, scale: f64) {
        self.area = area;
        self.scale = scale;
    }

    /// The height of a row, in pixels.
    fn row_height(&self) -> i64 {
        to_pixels(theme::CONTROL, self.scale)
    }

    /// The rows the area shows.
    fn visible(&self) -> usize {
        self.area.map_or(0, |area| {
            usize::try_from(area.height / self.row_height())
                .unwrap_or(0)
                .min(MAX_ROWS)
        })
    }

    /// Scrolls by `lines` lines of the wheel (up for a positive count), within the `entities`.
    pub(crate) fn scroll(&mut self, lines: f32, entities: u64) {
        let moved = (lines * WHEEL_ROWS).round() as i64;
        let last = usize::try_from(entities)
            .unwrap_or(usize::MAX)
            .saturating_sub(self.visible());
        let first = i64::try_from(self.first)
            .unwrap_or(i64::MAX)
            .saturating_sub(moved);
        self.first = usize::try_from(first.max(0)).unwrap_or(0).min(last);
    }

    /// The rank among the rows shown of the row under `point`, in pixels, if any.
    fn row_at(&self, (x, y): (f64, f64)) -> Option<usize> {
        let area = self.area?;
        if !area.contains(x, y) {
            return None;
        }
        let row = usize::try_from((y.floor() as i64 - area.y) / self.row_height()).ok()?;
        (row < self.count.min(self.visible())).then_some(row)
    }

    /// The entity of the row under `point`, if any.
    pub(crate) fn entity_at(&self, point: (f64, f64)) -> Option<EntityHandle> {
        self.row_at(point).map(|row| self.rows[row].0)
    }

    /// The middle of the row of rank `row` among those shown, and its entity, if shown.
    pub(crate) fn row(&self, row: usize) -> Option<((f64, f64), EntityHandle)> {
        let area = self.area?;
        if row >= self.count.min(self.visible()) {
            return None;
        }
        let height = self.row_height();
        let y = area.y + i64::try_from(row).ok()? * height + height / 2;
        Some((
            ((area.x + area.width / 2) as f64, y as f64),
            self.rows[row].0,
        ))
    }

    /// Reads its rows from `swarm` and paints them into `layer`, the row of `chosen` lit, if
    /// something it shows changed since. No allocation.
    pub(crate) fn paint(
        &mut self,
        layer: &mut Canvas,
        text: &Text,
        swarm: &mut Swarm,
        chosen: Option<EntityHandle>,
    ) -> Result<(), String> {
        let Some(area) = self.area else {
            self.painted = None;
            return Ok(());
        };
        let entities = swarm.entities();
        self.scroll(0.0, entities);
        let now = (area, self.first, chosen, entities, swarm.edits());
        if self.painted == Some(now) {
            return Ok(());
        }
        self.painted = Some(now);
        let visible = self.visible();
        self.count = swarm.rows(self.first, &mut self.rows[..visible])?;
        layer.fill(area.x, area.y, area.width, area.height, theme::PANEL);
        let height = self.row_height();
        let inset = to_pixels(theme::INSET, self.scale);
        let gap = to_pixels(theme::GAP, self.scale);
        let radius = to_pixels(theme::RADIUS_SMALL, self.scale);
        let side = to_pixels(SWATCH_POINTS, self.scale);
        let row_width = area.width - 2 * inset;
        for (rank, (entity, tint)) in (0..).zip(&self.rows[..self.count]) {
            let y = area.y + rank * height;
            if Some(*entity) == chosen {
                layer.fill_rounded(
                    (area.x + inset, y, row_width, height),
                    radius,
                    theme::ACCENT_SOFT,
                );
            }
            let swatch_x = area.x + inset + gap;
            let swatch = (swatch_x, y + (height - side) / 2, side, side);
            layer.fill_rounded(swatch, radius / 2, tint.pixel());
            self.text.clear();
            let _ = write!(self.text, "{ROW_WORD} {}", swarm::number(*entity));
            let x = swatch_x + side + gap;
            let line = text.fit(Style::Row, &self.text, area.x + inset + row_width - x);
            let line_y = text.centred(Style::Row, y, height);
            text.draw(layer, (x, line_y), Style::Row, theme::TEXT, line);
        }
        // Where the rows shown are among all: a bar on the right edge.
        if entities > 0 && area.height > 0 {
            let total = entities as f64;
            let bar_top = area.y + (self.first as f64 / total * area.height as f64) as i64;
            let bar_height =
                ((visible as f64 / total).min(1.0) * area.height as f64).max(1.0) as i64;
            let width = to_pixels(SCROLL_BAR_POINTS, self.scale);
            layer.fill(
                area.right() - width,
                bar_top,
                width,
                bar_height,
                theme::ELEVATED,
            );
        }
        Ok(())
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.painted = None;
    }
}

/// The texts of the fiche: the number, the three coordinates of the position, the three of the
/// velocity, the colour.
const VALUES: usize = 8;

/// The value of the entity chosen that the keys change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Value {
    /// One coordinate of its position.
    #[default]
    X,
    Y,
    Z,
    /// Its colour, along the palette.
    Colour,
}

impl Value {
    /// The value after this one, cycling.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::Z,
            Self::Z => Self::Colour,
            Self::Colour => Self::X,
        }
    }

    /// The axis of a coordinate, `None` for the colour.
    pub(crate) fn axis(self) -> Option<usize> {
        match self {
            Self::X => Some(0),
            Self::Y => Some(1),
            Self::Z => Some(2),
            Self::Colour => None,
        }
    }
}

/// The sections of the fiche, as the ECS names its components, and the name of their line.
const SECTIONS: [(&str, &str); 4] = [
    ("Entity", "Number"),
    ("apercu.position", "Position (m)"),
    ("apercu.velocity", "Velocity (m/step)"),
    ("apercu.tint", "Colour"),
];

/// The letters of the axes, beside their values.
const AXIS_LETTERS: [&str; 3] = ["X", "Y", "Z"];

/// What the fiche says of the keys that change a value.
const VALUE_KEYS: &str = "Tab: next value · [ and ]: change it";

/// What the fiche says with no entity chosen.
const NONE_CHOSEN: &str = "Choose an entity in the view or in the list.";

/// The fiche of the entity chosen.
pub(crate) struct Inspector {
    /// The entity shown, its number and colour, if one is.
    shown: Option<(u32, Tint)>,
    /// The texts of its values, in their rooms.
    values: [String; VALUES],
    /// The value the keys change.
    editing: Value,
    /// Whether the layer holds what it says.
    stale: bool,
}

impl Inspector {
    /// A fiche of no entity.
    pub(crate) fn new() -> Self {
        Self {
            shown: None,
            values: std::array::from_fn(|_| String::with_capacity(TEXT_BYTES)),
            editing: Value::default(),
            stale: true,
        }
    }

    /// The number of the entity it shows, if any.
    pub(crate) fn shown(&self) -> Option<u32> {
        self.shown.map(|(number, _)| number)
    }

    /// Writes the values of `chosen`, read in the ECS, or that none is chosen, and the value
    /// `editing` the keys change. In their rooms.
    pub(crate) fn update(&mut self, chosen: Option<(EntityHandle, EntityValues)>, editing: Value) {
        self.stale = true;
        self.editing = editing;
        for value in &mut self.values {
            value.clear();
        }
        let Some((entity, values)) = chosen else {
            self.shown = None;
            return;
        };
        self.shown = Some((swarm::number(entity), values.tint));
        let [number, x, y, z, along_x, along_y, along_z, tint] = &mut self.values;
        let _ = write!(number, "{}", swarm::number(entity));
        let point = values.position.at;
        for (text, value) in [(x, point.x), (y, point.y), (z, point.z)] {
            let _ = write!(text, "{value:.2}");
        }
        let step = values.velocity.per_step;
        for (text, value) in [(along_x, step.x), (along_y, step.y), (along_z, step.z)] {
            let _ = write!(text, "{value:.3}");
        }
        let colour = values.tint;
        let _ = write!(tint, "{}, {}, {}", colour.red, colour.green, colour.blue);
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.stale = true;
    }

    /// Paints the fiche in `area` of `layer`, `scale` pixels to the point, if it changed since:
    /// a section per component, its title in capitals, a line of property under it (its name in
    /// a column on the left, its fields on the right), a rule between two sections.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, text: &Text, area: Rect, scale: f64) {
        if !self.stale {
            return;
        }
        self.stale = false;
        layer.fill(area.x, area.y, area.width, area.height, theme::PANEL);
        let Some((_, tint)) = self.shown else {
            let room = area.width - 2 * to_pixels(theme::INSET, scale);
            let phrase = text.fit(Style::Row, NONE_CHOSEN, room);
            let x = area.x + (area.width - text.width(Style::Row, phrase)) / 2;
            let y = area.y + to_pixels(theme::HEADER, scale);
            text.draw(layer, (x, y), Style::Row, theme::MUTED, phrase);
            return;
        };
        let inset = to_pixels(theme::INSET, scale);
        let control = to_pixels(theme::CONTROL, scale);
        let gap = to_pixels(theme::GAP, scale);
        let (left, right) = (area.x + inset, area.right() - inset);
        let label_width =
            ((right - left) as f64 * theme::LABEL_SHARE).min(theme::LABEL_MAX * scale) as i64;
        let fields_left = left + label_width + gap;
        let mut y = area.y;
        for (rank, (title, name)) in SECTIONS.iter().enumerate() {
            if y + 2 * control > area.bottom() {
                return;
            }
            if rank > 0 {
                layer.fill(area.x, y, area.width, theme::EDGE_PIXELS, theme::BORDER);
            }
            let title_y = text.centred(Style::Section, y, control);
            let mut title_x = left;
            for word in title.split('.') {
                if title_x > left {
                    title_x =
                        text.draw(layer, (title_x, title_y), Style::Section, theme::MUTED, ".");
                }
                title_x = draw_capitals(layer, text, (title_x, title_y), word);
            }
            y += control;
            let label_y = text.centred(Style::Label, y, control);
            let label = text.fit(Style::Label, name, label_width - gap);
            text.draw(layer, (left, label_y), Style::Label, theme::MUTED, label);
            layer.fill(
                left + label_width,
                y,
                theme::EDGE_PIXELS,
                control,
                theme::BORDER,
            );
            let line = (y, control);
            match rank {
                0 => {
                    let value_y = text.centred(Style::Row, y, control);
                    text.draw(
                        layer,
                        (fields_left, value_y),
                        Style::Row,
                        theme::TEXT,
                        &self.values[0],
                    );
                }
                1 | 2 => {
                    let first = 1 + (rank - 1) * 3;
                    let editable = rank == 1;
                    self.paint_axes(
                        layer,
                        text,
                        (fields_left, right, line),
                        first,
                        editable,
                        scale,
                    );
                }
                _ => {
                    let lit = self.editing == Value::Colour;
                    let field = (fields_left, y, right - fields_left, control);
                    paint_field(layer, field, lit, scale);
                    let side = control - 2 * inset;
                    let swatch = (fields_left + inset, y + inset, side, side);
                    layer.fill_rounded(
                        swatch,
                        to_pixels(theme::RADIUS_SMALL, scale) / 2,
                        tint.pixel(),
                    );
                    let value_y = text.centred(Style::Row, y, control);
                    let x = fields_left + 2 * inset + side;
                    text.draw(
                        layer,
                        (x, value_y),
                        Style::Row,
                        theme::TEXT,
                        &self.values[7],
                    );
                }
            }
            y += control + gap;
        }
        if y + control <= area.bottom() {
            let help = text.fit(Style::Label, VALUE_KEYS, right - left);
            let help_y = text.centred(Style::Label, y, control);
            text.draw(layer, (left, help_y), Style::Label, theme::MUTED, help);
        }
    }

    /// Paints the three fields of an axis each, from the value `first` on, between `left` and
    /// `right` on the `line` (its top and height): a band of the colour of the axis at the start
    /// of each, its letter, its value; the field the keys change edged in the accent.
    fn paint_axes(
        &self,
        layer: &mut Canvas,
        text: &Text,
        (left, right, (y, height)): (i64, i64, (i64, i64)),
        first: usize,
        editable: bool,
        scale: f64,
    ) {
        let gap = to_pixels(theme::GAP, scale);
        let width = (right - left - 2 * gap) / 3;
        let band = to_pixels(theme::AXIS_BAND, scale);
        let padding = to_pixels(theme::INSET, scale) / 2;
        let colours = [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z];
        for axis in 0..3 {
            let x = left + i64::try_from(axis).unwrap_or(0) * (width + gap);
            let lit = editable && self.editing.axis() == Some(axis);
            paint_field(layer, (x, y, width, height), lit, scale);
            layer.fill(x, y, band, height, colours[axis]);
            let text_y = text.centred(Style::Label, y, height);
            let after = text.draw(
                layer,
                (x + band + padding, text_y),
                Style::Label,
                theme::MUTED,
                AXIS_LETTERS[axis],
            );
            let value = text.fit(
                Style::Row,
                &self.values[first + axis],
                x + width - after - 2 * padding,
            );
            let value_y = text.centred(Style::Row, y, height);
            text.draw_right(
                layer,
                (x + width - padding, value_y),
                Style::Row,
                theme::TEXT,
                value,
            );
        }
    }
}

/// Paints a field at `area` (left, top, width, height): its surface and its edge, the accent when
/// `lit` (the keys change it).
fn paint_field(
    layer: &mut Canvas,
    (x, y, width, height): (i64, i64, i64, i64),
    lit: bool,
    scale: f64,
) {
    let radius = to_pixels(theme::RADIUS_SMALL, scale);
    let edge = if lit { theme::ACCENT } else { theme::BORDER };
    layer.fill_rounded((x, y, width, height), radius, edge);
    let inner = theme::EDGE_PIXELS;
    layer.fill_rounded(
        (x + inner, y + inner, width - 2 * inner, height - 2 * inner),
        radius - inner,
        theme::SURFACE,
    );
}

/// Draws `word` in the capitals of a title of section from `at`: where it ends. No allocation:
/// sign by sign.
fn draw_capitals(layer: &mut Canvas, text: &Text, (mut x, y): (i64, i64), word: &str) -> i64 {
    let mut sign = [0_u8; 4];
    for letter in word.chars() {
        let capital = letter.to_ascii_uppercase().encode_utf8(&mut sign);
        x = text.draw(layer, (x, y), Style::Section, theme::MUTED, capital);
    }
    x
}

/// The height of the fiche, in pixels, at `scale` pixels to the point: its sections and its line
/// of help.
pub(crate) fn inspector_height(scale: f64) -> i64 {
    let control = to_pixels(theme::CONTROL, scale);
    let gap = to_pixels(theme::GAP, scale);
    SECTIONS.len() as i64 * (2 * control + gap) + control
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swarm::BASE_ENTITIES;

    const AREA: Rect = Rect {
        x: 0,
        y: 100,
        width: 440,
        height: 340,
    };

    #[test]
    fn the_list_scrolls_within_the_world_and_a_click_finds_its_row() -> Result<(), String> {
        let mut swarm = Swarm::new(BASE_ENTITIES, Some(120))?;
        let mut list = EntityList::new();
        list.place(Some(AREA), 2.0);
        let mut layer = Canvas::with_capacity(440 * 500);
        layer.resize(440, 500);
        let text = Text::load(std::path::Path::new("/no/such/font.ttf"));
        list.paint(&mut layer, &text, &mut swarm, None)?;
        let visible = list.visible();
        assert_eq!(visible, 6, "340 pixels, rows of 56");
        assert_eq!(list.count, visible);
        list.scroll(-1000.0, swarm.entities());
        assert_eq!(list.first, 400 - visible, "the last rows, no further");
        list.scroll(1000.0, swarm.entities());
        assert_eq!(list.first, 0);
        let Some((middle, entity)) = list.row(2) else {
            panic!("a third row");
        };
        assert_eq!(list.entity_at(middle), Some(entity));
        assert_eq!(list.entity_at((10.0, 99.0)), None, "above the rows");
        // The row chosen is lit.
        list.paint(&mut layer, &text, &mut swarm, Some(entity))?;
        assert_eq!(
            layer.pixel(AREA.width - 30, middle.1 as i64),
            Some(theme::ACCENT_SOFT)
        );
        Ok(())
    }

    #[test]
    fn the_fiche_says_the_components_of_the_entity_chosen() -> Result<(), String> {
        let mut swarm = Swarm::new(BASE_ENTITIES, Some(120))?;
        let values = EntityValues::newborn(0);
        let entity = swarm.create(&values)?;
        let mut fiche = Inspector::new();
        let rooms = fiche.values.each_ref().map(String::capacity);
        fiche.update(swarm.read(entity).map(|values| (entity, values)), Value::Z);
        assert_eq!(fiche.shown(), Some(swarm::number(entity)));
        assert_eq!(fiche.values[1..4], ["0.00", "2.00", "0.00"]);
        assert_eq!(fiche.values[4], "0.000");
        assert_eq!(fiche.values.each_ref().map(String::capacity), rooms);
        assert_eq!(Value::Colour.next(), Value::X);
        let mut layer = Canvas::with_capacity(700 * 500);
        layer.resize(700, 500);
        let area = Rect {
            x: 0,
            y: 0,
            width: 700,
            height: inspector_height(2.0),
        };
        let mut text = Text::load(std::path::Path::new("/System/Library/Fonts/SFNS.ttf"));
        text.prepare(2.0);
        fiche.paint(&mut layer, &text, area, 2.0);
        let pixels = layer.bytes().as_chunks::<4>().0;
        assert!(pixels.contains(&values.tint.pixel()), "its colour");
        assert!(
            pixels.contains(&theme::AXIS_Z) && pixels.contains(&theme::ACCENT),
            "z, lit"
        );
        fiche.update(None, Value::X);
        assert_eq!(fiche.shown(), None);
        Ok(())
    }
}
