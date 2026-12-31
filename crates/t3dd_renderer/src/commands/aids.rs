//! What the commands of the aids take and give, and the batches they stand for.

use t3dd_base::NanoDuration;
use t3dd_math::half::F16_MAX;
use t3dd_math::{AXES, Vec3, WorldPosition};
use t3dd_reflect::Reflect;

use super::forms::ID_BYTES;
use crate::helpers::batch::{ENDS, INK_CHANNELS};
use crate::helpers::given::ShownBatch;
use crate::helpers::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};
use crate::view::desc::ViewOutputId;

/// Fixed (math): how far from the origin of the world a point of an aid is at most, on each axis, in
/// metres: seven times the distance to the sun. Past it, the squares of the distances in pixels may
/// leave the reals of 32 bits the card computes with, for a view of 8 192 pixels whose near plane is
/// at a millimetre.
const FARTHEST_M: f64 = 1.0e12;

/// One aid, placed in the world.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(name = "render.helper_item", default)]
pub(crate) struct HelperItemForm {
    /// Its first point, `[x, y, z]` in metres: a corner of a box, the centre of a sphere, a point of
    /// the floor of a grid. Each coordinate is between -1e12 and 1e12.
    pub from: [f64; AXES],
    /// Its other point: the opposite corner of a box, a point of the surface of a sphere, the tip of
    /// an arrow; for a grid, as far as its cells are wide. The same bounds.
    pub to: [f64; AXES],
    /// Red, green, blue and opacity, from 0 to 255.
    pub color: [u8; INK_CHANNELS],
    /// How thick it is at each end, in pixels, in metres for a handle;
    /// `render.helpers.line_width_px` when both are zero. At most 65504 each. A grid reads
    /// none.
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

/// Why no image can draw `item`, the aid of rank `rank`: the field at fault, and its bound.
fn fault_of(rank: usize, item: &HelperItemForm) -> Option<String> {
    let is_near = |point: &[f64; AXES]| point.iter().all(|at| at.abs() <= FARTHEST_M);
    let far = [("from", &item.from), ("to", &item.to)]
        .into_iter()
        .find(|(_, point)| !is_near(point));
    if let Some((field, _)) = far {
        return Some(format!(
            "`{field}` of the aid {rank} has a coordinate out of the bounds: from -{FARTHEST_M:e} to {FARTHEST_M:e} metres"
        ));
    }
    let is_drawn = |width: &f32| (0.0..=F16_MAX).contains(width);
    (!item.widths.iter().all(is_drawn)).then(|| {
        format!("`widths` of the aid {rank} has a width out of the bounds: from 0 to {F16_MAX}")
    })
}

/// The batch `args` asks, its points counted from its first one, a grid with the other measures of
/// `grid`; or why it is refused.
pub(crate) fn batch_of(args: &HelpersAddArgs, grid: &GridLines) -> Result<HelperBatch, String> {
    let Some(first) = args.items.first() else {
        return Err("a batch draws one aid at least".into());
    };
    let mut items = args.items.iter().enumerate();
    if let Some(fault) = items.find_map(|(rank, item)| fault_of(rank, item)) {
        return Err(fault);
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
            return Err(
                "a grid is one aid, whose two points are as far as its cells are wide".into(),
            );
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
    use t3dd_math::half::{from_half, to_half};

    use super::*;
    use crate::helpers::batch::HelperStyle;
    use crate::helpers::given::{HelperRules, ViewHelpers};

    const RULES: HelperRules = HelperRules {
        capacity: 64,
        line_width_px: 1.0,
        grid: GridLines::USUAL,
        style: HelperStyle::USUAL,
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

    /// What the reals of the card do not hold is refused, the field and its bound said; what is at the
    /// bound is drawn with finite values. Fault to see failing: the points and the widths asked only to
    /// be finite.
    #[test]
    fn a_batch_past_the_reals_of_the_card_is_refused() {
        let args = |kind, item: HelperItemForm| HelpersAddArgs {
            kind,
            items: vec![HelperItemForm::default(), item],
            ..HelpersAddArgs::default()
        };
        let still = HelperItemForm::default();
        let far = |at: f64| HelperItemForm {
            to: [0.0, at, 0.0],
            ..still
        };
        let wide = |width: f32| HelperItemForm {
            widths: [1.0, width],
            ..still
        };
        let refused = |kind, item| {
            batch_of(&args(kind, item), &RULES.grid)
                .err()
                .unwrap_or_default()
        };
        for at in [1.0e300, -1.0e39, FARTHEST_M * 1.001, f64::NAN] {
            for kind in [HelperKind::Spheres, HelperKind::Lines] {
                let why = refused(kind, far(at));
                assert!(why.contains("`to` of the aid 1"), "{at}: {why}");
                assert!(why.contains("1e12 metres"), "{at}: {why}");
            }
        }
        for width in [65_505.0, f32::MAX, f32::NAN] {
            let why = refused(HelperKind::Handles, wide(width));
            assert!(why.contains("`widths` of the aid 1"), "{width}: {why}");
            assert!(why.contains("65504"), "{width}: {why}");
        }
        // The origin of a grid, and as far as its cells are wide.
        let mut grid = args(HelperKind::Grid, still);
        grid.items = vec![far(1.0e39)];
        assert!(batch_of(&grid, &RULES.grid).is_err());
        grid.items = vec![HelperItemForm {
            from: [-FARTHEST_M; AXES],
            to: [FARTHEST_M; AXES],
            ..still
        }];
        let drawn = batch_of(&grid, &RULES.grid).unwrap_or_else(|why| panic!("{why}"));
        assert!(drawn.grid.step.is_finite());

        let most = HelperItemForm {
            from: [-FARTHEST_M; AXES],
            to: [FARTHEST_M; AXES],
            widths: [F16_MAX; ENDS],
            ..still
        };
        let drawn = batch_of(&args(HelperKind::Spheres, most), &RULES.grid)
            .unwrap_or_else(|why| panic!("{why}"));
        let item = drawn.items[1];
        assert!((item.to - item.from).length().is_finite());
        assert!(item.widths.iter().all(|&w| from_half(to_half(w)) == w));
    }
}
