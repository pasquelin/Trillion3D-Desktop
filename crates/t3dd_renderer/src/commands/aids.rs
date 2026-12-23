//! What the commands of the aids take and give, and the batches they stand for.

use t3dd_base::NanoDuration;
use t3dd_math::{AXES, Vec3, WorldPosition};
use t3dd_reflect::Reflect;

use super::forms::ID_BYTES;
use crate::helpers::batch::{ENDS, INK_CHANNELS};
use crate::helpers::given::ShownBatch;
use crate::helpers::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};
use crate::view::desc::ViewOutputId;

/// One aid, placed in the world.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(name = "render.helper_item", default)]
pub(crate) struct HelperItemForm {
    /// Its first point, `[x, y, z]` in metres: a corner of a box, the centre of a sphere, a point of
    /// the floor of a grid.
    pub from: [f64; AXES],
    /// Its other point: the opposite corner of a box, a point of the surface of a sphere, the tip of
    /// an arrow; for a grid, as far as its cells are wide.
    pub to: [f64; AXES],
    /// Red, green, blue and opacity, from 0 to 255.
    pub color: [u8; INK_CHANNELS],
    /// How thick it is at each end, in pixels, in metres for a handle;
    /// `render.helpers.line_width_px` when both are zero. A grid reads none.
    pub widths: [f32; ENDS],
}

impl Default for HelperItemForm {
    fn default() -> Self {
        Self {
            from: [0.0; AXES],
            to: [0.0; AXES],
            color: [u8::MAX; INK_CHANNELS],
            widths: [0.0; ENDS],
        }
    }
}

/// The arguments of `render.helpers.add`.
#[t3dd_command::command_args]
#[reflect(name = "render.helpers_add_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HelpersAddArgs {
    /// The view, by its identifier.
    #[reflect(length(1..=ID_BYTES))]
    pub view: String,
    /// What the aids are.
    pub kind: HelperKind,
    /// Whether the objects of the scene hide them.
    pub depth: HelperDepth,
    /// The aids; one for a grid.
    pub items: Vec<HelperItemForm>,
    /// How long they stay, in milliseconds; until they are cleared when absent.
    #[reflect(range(1..=86_400_000))]
    pub duration_ms: Option<u32>,
}

/// The arguments of `render.helpers.clear`.
#[t3dd_command::command_args]
#[reflect(name = "render.helpers_clear_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HelpersClearArgs {
    /// The view, by its identifier.
    #[reflect(length(1..=ID_BYTES))]
    pub view: String,
    /// The batch, by the number `render.helpers.add` gave; every batch of a command when absent.
    pub batch: Option<u32>,
}

/// A batch of aids a command showed: its fields are those `render.helpers.add` takes.
#[t3dd_command::command_result]
#[reflect(name = "render.helper_batch_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HelperBatchEntry {
    /// Its number in its view.
    pub batch: u64,
    /// The view.
    pub view: String,
    /// What the aids are.
    pub kind: HelperKind,
    /// Whether the objects of the scene hide them.
    pub depth: HelperDepth,
    /// The aids.
    pub items: Vec<HelperItemForm>,
    /// How long they stay, in milliseconds.
    pub duration_ms: Option<u32>,
}

/// The batches taken away.
#[t3dd_command::command_result]
#[reflect(name = "render.helpers_clear_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HelpersClearResult {
    /// The batches, the oldest first: `render.helpers.add` draws each again.
    pub batches: Vec<HelperBatchEntry>,
}

/// The batch `args` asks, its points counted from its first one, a grid with the other measures of
/// `grid`; or why it is refused.
pub(crate) fn batch_of(
    args: &HelpersAddArgs,
    grid: &GridLines,
) -> Result<HelperBatch, &'static str> {
    let Some(first) = args.items.first() else {
        return Err("a batch draws one aid at least");
    };
    let is_whole = |item: &HelperItemForm| {
        let points = item.from.iter().chain(&item.to);
        let widths = item.widths.iter();
        points.copied().all(f64::is_finite) && widths.copied().all(|w| w.is_finite() && w >= 0.0)
    };
    if !args.items.iter().all(is_whole) {
        return Err("the points of an aid are finite, its widths finite and not negative");
    }
    let origin = WorldPosition::from_array(first.from);
    let mut batch = HelperBatch {
        kind: args.kind,
        depth: args.depth,
        origin,
        ..HelperBatch::default()
    };
    if args.kind == HelperKind::Grid {
        let step = WorldPosition::from_array(first.to)
            .relative_to(origin)
            .length();
        if args.items.len() != 1 || step <= 0.0 {
            return Err("a grid is one aid, whose two points are as far as its cells are wide");
        }
        let [.., opacity] = first.color;
        batch.grid = GridLines {
            step,
            shares: [f32::from(opacity) / f32::from(u8::MAX); ENDS],
            inks: [first.color; ENDS],
            ..*grid
        };
        return Ok(batch);
    }
    batch.items = args
        .items
        .iter()
        .map(|item| HelperItem {
            from: WorldPosition::from_array(item.from).relative_to(origin),
            to: WorldPosition::from_array(item.to).relative_to(origin),
            color: item.color,
            widths: item.widths,
        })
        .collect();
    Ok(batch)
}

/// How long `args` asks the batch to stay.
pub(crate) fn lasting(args: &HelpersAddArgs) -> Option<NanoDuration> {
    args.duration_ms
        .map(|ms| NanoDuration::from_millis(ms.into()))
}

impl HelperBatchEntry {
    /// The batch `args` drew in `view`, under the number `batch`.
    pub(crate) fn drawn(args: &HelpersAddArgs, view: ViewOutputId, batch: u64) -> Self {
        Self {
            batch,
            view: view.to_string(),
            kind: args.kind,
            depth: args.depth,
            items: args.items.clone(),
            duration_ms: args.duration_ms,
        }
    }

    /// The batch `held` of `view`, as it is drawn again.
    pub(crate) fn of(held: &ShownBatch, view: ViewOutputId) -> Self {
        let batch = &held.batch;
        let place = |point: Vec3| {
            let [x, y, z] = batch.origin.to_array();
            let [right, up, back] = point.to_array().map(f64::from);
            [x + right, y + up, z + back]
        };
        let items = if batch.kind == HelperKind::Grid {
            vec![HelperItemForm {
                from: place(Vec3::ZERO),
                to: place(Vec3::X * batch.grid.step),
                color: batch.grid.inks[0],
                ..HelperItemForm::default()
            }]
        } else {
            let items = batch.items.iter();
            items
                .map(|item| HelperItemForm {
                    from: place(item.from),
                    to: place(item.to),
                    color: item.color,
                    widths: item.widths,
                })
                .collect()
        };
        let lasts = held.lasts.map(|lasts| lasts.0 / t3dd_base::NS_PER_MS);
        Self {
            batch: held.id,
            view: view.to_string(),
            kind: batch.kind,
            depth: batch.depth,
            items,
            duration_ms: lasts.map(t3dd_base::saturated_u32_of),
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::RawHandle;

    use super::*;
    use crate::helpers::given::{HelperRules, ViewHelpers};

    const RULES: HelperRules = HelperRules {
        capacity: 64,
        line_width_px: 1.0,
        grid: GridLines::USUAL,
    };

    /// What a batch cleared says draws the same batch, far from the origin of the world too. Fault to
    /// see failing: the points given relative to the origin of the batch.
    #[test]
    fn a_batch_cleared_is_drawn_again_the_same() {
        let view = ViewOutputId::from_raw(RawHandle::new(3, core::num::NonZeroU32::MIN));
        for kind in [HelperKind::Boxes, HelperKind::Grid] {
            let args = HelpersAddArgs {
                view: view.to_string(),
                kind,
                depth: HelperDepth::OnTop,
                items: vec![HelperItemForm {
                    from: [1.0e7, 2.0, -3.0],
                    to: [1.0e7 + 0.5, 2.0, -3.0],
                    color: [1, 2, 3, 4],
                    widths: [0.0, 0.0],
                }],
                duration_ms: Some(1_500),
            };
            let batch = batch_of(&args, &RULES.grid).unwrap_or_else(|why| panic!("{why}"));
            let mut helpers = ViewHelpers::default();
            assert_eq!(helpers.show(batch, lasting(&args), &RULES), Some(1));
            let taken = helpers.clear(Some(1), &RULES);
            let entry = HelperBatchEntry::of(&taken[0], view);
            assert_eq!(entry, HelperBatchEntry::drawn(&args, view, 1));
        }
    }

    /// What no image can draw is refused. Fault to see failing: a grid without a step taken.
    #[test]
    fn a_batch_no_image_draws_is_refused() {
        let args = |kind, items| HelpersAddArgs {
            kind,
            items,
            ..HelpersAddArgs::default()
        };
        let asked = |args| batch_of(&args, &RULES.grid);
        let still = HelperItemForm::default();
        assert!(asked(args(HelperKind::Lines, Vec::new())).is_err());
        assert!(asked(args(HelperKind::Grid, vec![still])).is_err());
        let endless = HelperItemForm {
            to: [f64::INFINITY, 0.0, 0.0],
            ..still
        };
        assert!(asked(args(HelperKind::Lines, vec![endless])).is_err());
        let thin = HelperItemForm {
            widths: [-1.0, 1.0],
            ..still
        };
        assert!(asked(args(HelperKind::Lines, vec![thin])).is_err());
        assert!(asked(args(HelperKind::Lines, vec![still])).is_ok());
    }
}
