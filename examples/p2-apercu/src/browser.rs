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

use crate::canvas::{Canvas, Pixel};
use crate::editor::palette;
use crate::font;
use crate::panel::Rect;
use crate::swarm::{self, EntityValues, Swarm, Tint};

/// The side of a dot of the font, in points.
const DOT_POINTS: f64 = 1.5;

/// The height of a row of the list, in points.
const ROW_POINTS: f64 = 17.0;

/// The space between the edge of a column and its text, in points.
const PADDING_POINTS: f64 = 8.0;

/// The side of the square of a colour, in dots.
const SWATCH_DOTS: i64 = 7;

/// The width of the bar that says where the list is scrolled, in points.
const SCROLL_BAR_POINTS: f64 = 3.0;

/// The rows the list holds at most: a column taller shows this many.
const MAX_ROWS: usize = 256;

/// The rows a line of the wheel scrolls.
const WHEEL_ROWS: f32 = 3.0;

/// The room reserved for a text, in bytes.
const TEXT_BYTES: usize = 64;

/// What the list says of an entity before its number.
const ROW_WORD: &str = "ENTITY";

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
        to_pixels(ROW_POINTS, self.scale)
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
        layer.fill(area.x, area.y, area.width, area.height, palette::COLUMN);
        let (dot, height) = (to_pixels(DOT_POINTS, self.scale), self.row_height());
        let padding = to_pixels(PADDING_POINTS, self.scale);
        let text_top = (height - font::GLYPH_HEIGHT * dot) / 2;
        for (rank, (entity, tint)) in (0..).zip(&self.rows[..self.count]) {
            let y = area.y + rank * height;
            if Some(*entity) == chosen {
                layer.fill(area.x, y, area.width, height, palette::CHOSEN);
            }
            let side = SWATCH_DOTS * dot;
            layer.fill(area.x + padding, y + text_top, side, side, tint.pixel());
            self.text.clear();
            let _ = write!(self.text, "{ROW_WORD} {}", swarm::number(*entity));
            let x = area.x + padding + side + font::ADVANCE * dot;
            font::draw(layer, x, y + text_top, dot, palette::INK, &self.text);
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
                palette::DIM,
            );
        }
        Ok(())
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.painted = None;
    }
}

/// The lines of the fiche: a name and a value each, or a title of a component (no value).
const LINES: usize = 9;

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

    /// What the fiche calls it.
    fn name(self) -> &'static str {
        match self {
            Self::X => "POSITION X",
            Self::Y => "POSITION Y",
            Self::Z => "POSITION Z",
            Self::Colour => "TINT",
        }
    }
}

/// What the fiche says of the keys that change a value.
const VALUE_KEYS: &str = "TAB: NEXT  [ ]: CHANGE";

/// The titles of the components, as the ECS names them.
const POSITION_TITLE: &str = "APERCU.POSITION";
const VELOCITY_TITLE: &str = "APERCU.VELOCITY";
const TINT_TITLE: &str = "APERCU.TINT";

/// What the fiche says with no entity chosen.
const NONE_CHOSEN: [&str; 3] = [
    "NO ENTITY CHOSEN.",
    "CLICK ONE IN THE VIEW",
    "OR IN THE LIST.",
];

/// The space between two lines of the fiche, in dots.
const LINE_GAP_DOTS: i64 = 4;

/// The fiche of the entity chosen.
pub(crate) struct Inspector {
    /// The entity shown, its number and colour, if one is.
    shown: Option<(u32, Tint)>,
    /// The values of the lines, in their rooms.
    values: [String; LINES],
    /// Whether the layer holds what it says.
    stale: bool,
}

impl Inspector {
    /// A fiche of no entity.
    pub(crate) fn new() -> Self {
        Self {
            shown: None,
            values: std::array::from_fn(|_| String::with_capacity(TEXT_BYTES)),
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
        for value in &mut self.values {
            value.clear();
        }
        let Some((entity, values)) = chosen else {
            self.shown = None;
            return;
        };
        self.shown = Some((swarm::number(entity), values.tint));
        let [number, _, at, _, per_step, _, tint, edited, keys] = &mut self.values;
        edited.push_str(editing.name());
        keys.push_str(VALUE_KEYS);
        let _ = write!(number, "{}", swarm::number(entity));
        let point = values.position.at;
        let _ = write!(at, "{:.2} {:.2} {:.2} M", point.x, point.y, point.z);
        let step = values.velocity.per_step;
        let _ = write!(per_step, "{:.3} {:.3} {:.3} M", step.x, step.y, step.z);
        let colour = values.tint;
        let _ = write!(tint, "{} {} {}", colour.red, colour.green, colour.blue);
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.stale = true;
    }

    /// Paints the fiche in `area` of `layer`, `scale` pixels to the point, if it changed since.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, area: Rect, scale: f64) {
        if !self.stale {
            return;
        }
        self.stale = false;
        layer.fill(area.x, area.y, area.width, area.height, palette::COLUMN);
        let dot = to_pixels(DOT_POINTS, scale);
        let padding = to_pixels(PADDING_POINTS, scale);
        let (left, right) = (area.x + padding, area.right() - padding);
        let line = (font::GLYPH_HEIGHT + LINE_GAP_DOTS) * dot;
        let room = (right - left) / dot;
        let y_of = |rank: i64| area.y + padding + rank * line;
        let Some((_, tint)) = self.shown else {
            for (rank, text) in (0..).zip(NONE_CHOSEN) {
                let text = font::prefix_within(text, room);
                font::draw(layer, left, y_of(rank), dot, palette::NAME, text);
            }
            return;
        };
        let names: [(&str, Pixel); LINES] = [
            ("NUMBER", palette::NAME),
            (POSITION_TITLE, palette::TITLE),
            ("AT", palette::NAME),
            (VELOCITY_TITLE, palette::TITLE),
            ("PER STEP", palette::NAME),
            (TINT_TITLE, palette::TITLE),
            ("RGB", palette::NAME),
            ("KEYS CHANGE", palette::TITLE),
            ("", palette::NAME),
        ];
        for (rank, ((name, ink), value)) in (0..).zip(names.iter().zip(&self.values)) {
            let y = y_of(rank);
            if y + font::GLYPH_HEIGHT * dot > area.bottom() {
                break;
            }
            font::draw(layer, left, y, dot, *ink, name);
            let value =
                font::prefix_within(value, room - font::width_in_dots(name) - font::ADVANCE);
            let x = right - font::width_in_dots(value) * dot;
            font::draw(layer, x, y, dot, palette::INK, value);
        }
        // The colour itself, beside the number.
        let side = SWATCH_DOTS * dot;
        let x = left + (font::width_in_dots(names[0].0) + font::ADVANCE) * dot;
        layer.fill(x, y_of(0), side, side, tint.pixel());
    }
}

/// The height of the fiche, in pixels, at `scale` pixels to the point.
pub(crate) fn inspector_height(scale: f64) -> i64 {
    let dot = to_pixels(DOT_POINTS, scale);
    2 * to_pixels(PADDING_POINTS, scale) + LINES as i64 * (font::GLYPH_HEIGHT + LINE_GAP_DOTS) * dot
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
        list.paint(&mut layer, &mut swarm, None)?;
        let visible = list.visible();
        assert_eq!(visible, 10, "340 pixels, rows of 34");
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
        list.paint(&mut layer, &mut swarm, Some(entity))?;
        assert_eq!(
            layer.pixel(AREA.width - 20, middle.1 as i64),
            Some(palette::CHOSEN)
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
        assert_eq!(fiche.values[7], "POSITION Z");
        assert_eq!(Value::Colour.next(), Value::X);
        assert_eq!(fiche.shown(), Some(swarm::number(entity)));
        assert_eq!(fiche.values[2], "0.00 2.00 0.00 M");
        assert_eq!(fiche.values[4], "0.000 0.000 0.000 M");
        assert_eq!(fiche.values.each_ref().map(String::capacity), rooms);
        let mut layer = Canvas::with_capacity(600 * 400);
        layer.resize(600, 400);
        let area = Rect {
            x: 0,
            y: 0,
            width: 600,
            height: inspector_height(2.0),
        };
        fiche.paint(&mut layer, area, 2.0);
        assert!(
            layer
                .bytes()
                .as_chunks::<4>()
                .0
                .contains(&values.tint.pixel())
        );
        fiche.update(None, Value::X);
        assert_eq!(fiche.shown(), None);
        Ok(())
    }
}
