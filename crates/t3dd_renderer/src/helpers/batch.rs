//! A batch of aids: what is asked, and its form for the card.

use t3dd_frame::publish::split_position;
use t3dd_math::half::to_half;
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::Reflect;

use crate::scene::at;
use crate::shaders::generated::{GridRecord, HelperOrigin, HelperRecord};

/// Fixed (format): the bytes of a record: an aid, the origin of a batch, a third of a grid.
pub(crate) const RECORD_BYTES: usize = size_of::<HelperRecord>();
/// Fixed (format): the records of a grid.
const GRID_RECORDS: usize = size_of::<GridRecord>() / RECORD_BYTES;
/// Fixed (format): the words of a record.
const RECORD_WORDS: usize = RECORD_BYTES / size_of::<u32>();
/// Fixed (math): the vertices of a segment, two triangles.
const SEGMENT_VERTICES: u32 = 6;
/// Fixed (math): the vertices of the one triangle of a grid.
const GRID_VERTICES: u32 = 3;
/// Fixed (math): the edges of a box.
const BOX_EDGES: u32 = 12;
/// Fixed (structure): the segments of a circle, as `helpers.slang` draws it.
const CIRCLE_SEGMENTS: u32 = 32;
/// Fixed (math): the circles of a sphere, one across each axis.
const CIRCLES: u32 = 3;
/// Fixed (structure): the segments of an arrow: its shaft and its head.
const ARROW_SEGMENTS: u32 = 2;
/// Fixed (format): the ends of an aid, each with its width.
pub const ENDS: usize = 2;
/// Fixed (format): the channels of an ink: red, green, blue, opacity.
pub const INK_CHANNELS: usize = 4;

/// What the aids of a batch are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[reflect(name = "render.helper_kind")]
pub enum HelperKind {
    /// Lines, each from a point to another.
    #[default]
    Lines,
    /// Boxes along the axes of the world, by two opposite corners: their edges.
    Boxes,
    /// Spheres, by their centre and a point of their surface: three circles.
    Spheres,
    /// Arrows, each from a point to its tip.
    Arrows,
    /// The parts of a handle, each from a point to another, as thick in metres as it says at each
    /// end: a shaft, or a tip that ends in a point.
    Handles,
    /// The grid of the floor, at the height of the origin of the batch.
    Grid,
}

impl HelperKind {
    /// Its number in `helpers.slang`.
    const fn word(self) -> u32 {
        match self {
            Self::Lines => 0,
            Self::Boxes => 1,
            Self::Spheres => 2,
            Self::Arrows => 3,
            Self::Handles => 4,
            Self::Grid => 5,
        }
    }

    /// The vertices an aid is drawn with.
    const fn vertices(self) -> u32 {
        let segments = match self {
            Self::Lines | Self::Handles => 1,
            Self::Boxes => BOX_EDGES,
            Self::Spheres => CIRCLES * CIRCLE_SEGMENTS,
            Self::Arrows => ARROW_SEGMENTS,
            Self::Grid => return GRID_VERTICES,
        };
        segments * SEGMENT_VERTICES
    }
}

/// Whether the objects of the scene hide a batch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[reflect(name = "render.helper_depth")]
pub enum HelperDepth {
    /// What is nearer hides it.
    #[default]
    Tested,
    /// It is seen through everything.
    OnTop,
}

/// One aid of a batch, its points relative to the origin of the batch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HelperItem {
    /// Its first point: a corner of a box, the centre of a sphere.
    pub from: Vec3,
    /// Its other point.
    pub to: Vec3,
    /// Red, green, blue and opacity, as an interface writes them.
    pub color: [u8; INK_CHANNELS],
    /// How thick it is at each end, in pixels, in metres for a handle; at zero both,
    /// `render.helpers.line_width_px`. A box, a sphere and a shaft take the first one.
    pub widths: [f32; ENDS],
}

/// The measures of the grid of a floor. None follows the camera: the grid stays the same as it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLines {
    /// The side of the finest cells, in metres.
    pub step: f32,
    /// The sizes of cells, eight at most, and how many cells of a size span one of the next.
    pub sizes: u32,
    /// The lines of a size for one of the next.
    pub major: u32,
    /// The most opacity of a line, and of an axis.
    pub shares: [f32; ENDS],
    /// How thick a line is, and an axis, in pixels.
    pub widths_px: [f32; ENDS],
    /// How many pixels the edge of a line is spread over: one, a line without steps.
    pub softness: f32,
    /// The pixels between two lines of a size from which it shows whole, then at which it is gone.
    pub fade_px: [f32; ENDS],
    /// The opacity under which a line lays nothing.
    pub faintest: f32,
    /// How far the floor begins to fade, and is gone, in heights of the eye over it.
    pub haze: [f32; ENDS],
    /// The least height counted for it, in metres.
    pub haze_least_m: f32,
    /// The ink of the lines, and that of the lines of the next size.
    pub inks: [[u8; INK_CHANNELS]; ENDS],
    /// The ink of the axis x, and of the axis z.
    pub axes: [[u8; INK_CHANNELS]; ENDS],
    /// Whether the lines that fade leave their average tint on the background.
    pub tinted: bool,
}

impl Default for GridLines {
    /// A grid of one metre, grey, its axes red and blue.
    fn default() -> Self {
        Self {
            step: 1.0,
            sizes: 5,
            major: 10,
            shares: [0.5, 1.0],
            widths_px: [1.0, 1.5],
            softness: 1.0,
            fade_px: [16.0, 4.0],
            faintest: 0.0,
            haze: [20.0, 60.0],
            haze_least_m: 1.0,
            inks: [[110, 110, 110, 255], [150, 150, 150, 255]],
            axes: [[200, 70, 70, 255], [70, 100, 200, 255]],
            tinted: false,
        }
    }
}

impl GridLines {
    /// Its form for the card.
    pub(crate) fn record(&self) -> GridRecord {
        let ink = u32::from_le_bytes;
        GridRecord {
            step: self.step,
            sizes: self.sizes,
            // A small whole number: exact.
            major: self.major as f32,
            ink_share: self.shares[0],
            axis_share: self.shares[1],
            line_px: self.widths_px[0],
            axis_px: self.widths_px[1],
            softness: self.softness,
            fade_whole: self.fade_px[0],
            fade_gone: self.fade_px[1],
            faintest: self.faintest,
            haze_start: self.haze[0],
            haze_end: self.haze[1],
            haze_least: self.haze_least_m,
            ink_line: ink(self.inks[0]),
            ink_major: ink(self.inks[1]),
            ink_axis_x: ink(self.axes[0]),
            ink_axis_z: ink(self.axes[1]),
            tinted: self.tinted.into(),
            ..GridRecord::default()
        }
    }
}

/// Aids of one kind, drawn by one draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HelperBatch {
    /// What they are.
    pub kind: HelperKind,
    /// Whether the objects of the scene hide them.
    pub depth: HelperDepth,
    /// Where their points are counted from.
    pub origin: WorldPosition,
    /// The aids; a grid reads none.
    pub items: Vec<HelperItem>,
    /// The measures of a grid; the other kinds read none.
    pub grid: GridLines,
}

impl HelperBatch {
    /// The records it takes on the card: its origin, then what it draws; none when it draws nothing.
    pub(crate) fn records(&self) -> usize {
        match (self.kind, self.items.len()) {
            (HelperKind::Grid, _) => 1 + GRID_RECORDS,
            (_, 0) => 0,
            (_, items) => 1 + items,
        }
    }
}

/// Makes `to` the batches `from`, its room used again.
pub(crate) fn copy_batches(to: &mut Vec<HelperBatch>, from: &[HelperBatch]) {
    to.resize_with(from.len(), HelperBatch::default);
    for (to, from) in to.iter_mut().zip(from) {
        let mut items = core::mem::take(&mut to.items);
        items.clear();
        items.extend_from_slice(&from.items);
        *to = HelperBatch {
            items,
            kind: from.kind,
            depth: from.depth,
            origin: from.origin,
            grid: from.grid,
        };
    }
}

/// One draw: a batch among the records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HelperDraw {
    pub(crate) kind: HelperKind,
    /// The number of `kind` in the shaders.
    pub(crate) kind_word: u32,
    pub(crate) on_top: bool,
    /// The word its records begin at.
    pub(crate) first: u32,
    pub(crate) vertices: u32,
    pub(crate) instances: u32,
}

/// Batches in the form the card reads, in their order.
#[derive(Debug, Default)]
pub(crate) struct Encoded {
    pub(crate) records: Vec<HelperRecord>,
    pub(crate) draws: Vec<HelperDraw>,
}

impl Encoded {
    /// Room for `capacity` records, and for as many draws as they may make.
    pub(crate) fn with_room(capacity: u32) -> Self {
        let capacity = at(capacity);
        Self {
            records: Vec::with_capacity(capacity),
            // A batch takes two records at least.
            draws: Vec::with_capacity(capacity / 2),
        }
    }

    /// Writes `batches` in the place of what was there, `capacity` records at most: a batch past them
    /// is left out. A width not said is `line_width_px`.
    pub(crate) fn write<'b>(
        &mut self,
        batches: impl Iterator<Item = &'b HelperBatch>,
        (capacity, line_width_px): (u32, f32),
    ) {
        self.records.clear();
        self.draws.clear();
        for batch in batches {
            let count = batch.records();
            let first = self.records.len();
            if count == 0 || first + count > at(capacity) {
                continue;
            }
            let (high, low) = split_position(batch.origin);
            self.records.push(bytemuck::cast(HelperOrigin {
                high,
                low,
                ..HelperOrigin::default()
            }));
            let instances = if batch.kind == HelperKind::Grid {
                let grid: [HelperRecord; GRID_RECORDS] = bytemuck::cast(batch.grid.record());
                self.records.extend_from_slice(&grid);
                1
            } else {
                let items = batch.items.iter();
                self.records
                    .extend(items.map(|item| record_of(item, line_width_px)));
                batch.items.len()
            };
            self.draws.push(HelperDraw {
                kind: batch.kind,
                kind_word: batch.kind.word(),
                on_top: batch.depth == HelperDepth::OnTop,
                first: t3dd_base::saturated_u32(first * RECORD_WORDS),
                vertices: batch.kind.vertices(),
                instances: t3dd_base::saturated_u32(instances),
            });
        }
    }

    /// Takes the content of `other`, its own room used again: nothing is allocated where it has as
    /// much.
    pub(crate) fn take(&mut self, other: &Self) {
        self.records.clear();
        self.records.extend_from_slice(&other.records);
        self.draws.clear();
        self.draws.extend_from_slice(&other.draws);
    }

    /// The bytes of its records.
    pub(crate) fn bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.records)
    }
}

/// `item` as the card reads it.
fn record_of(item: &HelperItem, line_width_px: f32) -> HelperRecord {
    let widths = if item.widths == [0.0; ENDS] {
        [line_width_px; ENDS]
    } else {
        item.widths
    };
    let [start, end] = widths.map(|width| u32::from(to_half(width.max(0.0))));
    HelperRecord {
        from: item.from.to_array(),
        to: item.to.to_array(),
        color: u32::from_le_bytes(item.color),
        widths: start | (end << u16::BITS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(count: usize) -> HelperBatch {
        HelperBatch {
            items: vec![
                HelperItem {
                    to: Vec3::X,
                    color: [1, 2, 3, 4],
                    ..HelperItem::default()
                };
                count
            ],
            origin: WorldPosition::from_array([1.0e7 + 0.25, 0.0, -3.0]),
            ..HelperBatch::default()
        }
    }

    /// Each batch begins by its origin, in two parts, and each draw names the word of its own; the
    /// width of the setting is that of an aid that says none. Faults to see failing: the draws named
    /// by records, not by words; the low part forgotten.
    #[test]
    fn batches_follow_one_another_behind_their_origins() {
        let grid = HelperBatch {
            kind: HelperKind::Grid,
            ..HelperBatch::default()
        };
        let mut handle = lines(1);
        handle.kind = HelperKind::Handles;
        handle.depth = HelperDepth::OnTop;
        handle.items[0].widths = [0.5, 0.0];
        let batches = [grid, lines(0), lines(2), handle];
        let mut encoded = Encoded::default();
        encoded.write(batches.iter(), (64, 1.5));
        let first: Vec<_> = encoded
            .draws
            .iter()
            .map(|draw| (draw.kind, draw.first, draw.instances, draw.on_top))
            .collect();
        assert_eq!(
            first,
            [
                (HelperKind::Grid, 0, 1, false),
                (HelperKind::Lines, 32, 2, false),
                (HelperKind::Handles, 56, 1, true),
            ]
        );
        let origin: HelperOrigin = bytemuck::cast(encoded.records[4]);
        assert_eq!(origin.high, [1.0e7, 0.0, -3.0]);
        assert_eq!(origin.low, [0.25, 0.0, 0.0]);
        let width = u32::from(to_half(1.5));
        assert_eq!(encoded.records[5].widths, width | (width << 16));
        assert_eq!(encoded.records[5].color, 0x0403_0201);
        assert_eq!(encoded.records[8].widths, u32::from(to_half(0.5)));
        // A batch past the room is left out whole, one after it still has its place.
        encoded.write(batches.iter(), (6, 1.5));
        let kinds: Vec<_> = encoded.draws.iter().map(|draw| draw.kind).collect();
        assert_eq!(kinds, [HelperKind::Grid, HelperKind::Handles]);
    }

    /// The numbers of the kinds, the segments and the vertices are those of the shader. Fault to see
    /// failing: the segments of a circle changed on one side.
    #[test]
    fn the_kinds_are_those_of_the_shader() {
        let source = include_str!("../../shaders/helpers.slang");
        let says = |name: &str, value: u32| {
            let text = format!("static const uint {name} = {value};");
            assert!(source.contains(&text), "{text}");
        };
        says("KIND_LINES", HelperKind::Lines.word());
        says("KIND_BOXES", HelperKind::Boxes.word());
        says("KIND_SPHERES", HelperKind::Spheres.word());
        says("KIND_ARROWS", HelperKind::Arrows.word());
        says("KIND_HANDLES", HelperKind::Handles.word());
        says("CIRCLE_SEGMENTS", CIRCLE_SEGMENTS);
        says("SEGMENT_VERTICES", SEGMENT_VERTICES);
    }

    /// Batches copied over others are the same, whatever was there. Fault to see failing: the aids of
    /// the batch before kept.
    #[test]
    fn a_copy_of_batches_is_equal() {
        let mut held = vec![lines(3), lines(1), lines(9)];
        let next = [lines(2), HelperBatch::default()];
        copy_batches(&mut held, &next);
        assert_eq!(held, next);
    }
}
