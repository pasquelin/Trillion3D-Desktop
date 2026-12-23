//! The aids of the views on the card: the grid of the floor, the lines, what hides them and what does
//! not.

use t3dd_base::test_support::within_limit;
use t3dd_gpu::EXTENT_AXES;
use t3dd_math::{AXES, Quat, Vec3, WorldPosition};

use super::{FOV, cube, open, perspective, wide};
use crate::helpers::grid::{GridView, Inks, color_at};
use crate::helpers::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};
use crate::module::rig::Rig;
use crate::module::rig::probe::Seen;
use crate::view::camera::CameraPlace;
use crate::view::desc::{ViewKind, ViewOutputId};

/// Fixed (test): the distance ahead of the aids of the tests, in metres.
const AHEAD: f64 = 8.0;
/// Fixed (test): how far a channel of the card may be from that of the processor, the lines being
/// found by another order of operations.
const GRID_TOLERANCE: f32 = 0.02;
/// Fixed (test): the least change of a channel that shows an aid.
const INKED: f32 = 0.05;

/// An aid from `from` to `to`, opaque.
fn item(from: [f32; AXES], to: [f32; AXES]) -> HelperItem {
    HelperItem {
        from: Vec3::from_array(from),
        to: Vec3::from_array(to),
        color: [255, 0, 255, 255],
        widths: [3.0, 3.0],
    }
}

/// One batch of `item`, its points counted from `AHEAD` metres before `eye`.
fn batch(kind: HelperKind, depth: HelperDepth, item: HelperItem, eye: [f64; AXES]) -> HelperBatch {
    let [x, y, z] = eye;
    HelperBatch {
        kind,
        depth,
        origin: WorldPosition::from_array([x, y, z - AHEAD]),
        items: vec![item],
        ..HelperBatch::default()
    }
}

/// What `view` shows with `batches`, once they are on the card.
fn with(rig: &mut Rig, view: ViewOutputId, batches: &[HelperBatch]) -> Seen {
    assert_eq!(rig.views().set_helpers(view, batches), Ok(()));
    rig.settle();
    rig.seen(0, view)
}

/// The pixels that differ from `before` to `after`.
fn inked(before: &Seen, after: &Seen) -> Vec<[u32; EXTENT_AXES]> {
    let differs = |at: &[u32; EXTENT_AXES]| {
        let rank = before.rank(*at);
        let channels = before.color[rank].iter().zip(after.color[rank]);
        channels.fold(0.0_f32, |most, (a, b)| most.max((a - b).abs())) > INKED
    };
    before.pixels().filter(differs).collect()
}

/// The pixel of a point `x` and `y` metres from the middle, `AHEAD` metres ahead.
fn pixel(x: f64, y: f64) -> [u32; EXTENT_AXES] {
    let per_metre = 120.0 / (AHEAD * f64::from(FOV * 0.5).tan());
    [
        (160.0 + x * per_metre) as u32,
        (120.0 - y * per_metre) as u32,
    ]
}

/// Holds the grid of the card to the reckoning of the processor at every pixel, over the sky and under
/// an object, seen from `eye`: `origin` is where a crossing of its largest cells is from there.
fn holds_the_grid(eye: [f64; AXES], origin: Vec3) {
    within_limit(move || {
        let Some(mut rig) = open(wide()) else { return };
        let [x, _, z] = eye;
        let _ = rig.add(0, cube([x - 0.4, 0.5, z - 6.0]));
        let rotation = Quat::from_axis_angle(Vec3::X, -0.25);
        let place = CameraPlace::new(WorldPosition::from_array(eye), rotation);
        let view = rig.open_view(0, ViewKind::Editor, perspective(), place);
        rig.settle();
        let before = rig.seen(0, view);
        let lines = GridLines {
            tinted: true,
            ..GridLines::USUAL
        };
        let grid = HelperBatch {
            kind: HelperKind::Grid,
            grid: lines,
            ..HelperBatch::default()
        };
        let after = with(&mut rig, view, &[grid]);
        let seen_from = GridView {
            extent: after.extent,
            rotation,
            vertical_fov_rad: FOV,
            origin,
        };
        let mut most = 0.0_f32;
        for at in after.pixels() {
            let rank = after.rank(at);
            // The cube stands on the floor: it hides all of it that it covers.
            let laid = if after.slot(at).is_some() {
                [0.0; 4]
            } else {
                color_at(&lines, &seen_from, at, (true, Inks::Linear))
            };
            most = most.max(laid[3]);
            for channel in 0..AXES {
                let wanted = before.color[rank][channel] * (1.0 - laid[3]) + laid[channel];
                let shown = after.color[rank][channel];
                assert!(
                    (shown - wanted).abs() <= GRID_TOLERANCE,
                    "the pixel {at:?}, channel {channel}: {shown}, not {wanted}"
                );
            }
        }
        assert!(most > 0.4, "lines are seen: {most}");
    });
}

/// The grid near its origin. Fault to see failing: the row of a pixel read upwards; an ink mixed as it
/// is written.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn the_grid_of_the_card_is_that_of_the_processor() {
    holds_the_grid([0.4, 1.7, 0.0], Vec3::new(-0.4, -1.7, 0.0));
}

/// The grid thousands of kilometres from its origin has every line at its place. Fault to see failing:
/// its lines counted from its origin.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn the_grid_far_from_its_origin_keeps_its_lines() {
    let eye = [2.0e6 + 200.4, 1.7, -3.0e6 + 200.0];
    holds_the_grid(eye, Vec3::new(-200.4, -1.7, -200.0));
}

/// An object hides the line behind it, and does not hide the one drawn over everything. Fault to see
/// failing: the depth compared the other way.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn an_object_hides_the_aids_that_are_tested_only() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        let _ = rig.add(0, cube([0.0, 0.0, -6.0]));
        let view = rig.open_view(0, ViewKind::Editor, perspective(), CameraPlace::default());
        rig.settle();
        let before = rig.seen(0, view);
        let line = item([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        let shown = |rig: &mut Rig, depth| {
            let batch = batch(HelperKind::Lines, depth, line, [0.0; AXES]);
            let after = with(rig, view, &[batch]);
            inked(&before, &after)
        };
        let tested = shown(&mut rig, HelperDepth::Tested);
        assert!(!tested.contains(&pixel(0.0, 0.0)), "behind the cube");
        assert!(tested.contains(&pixel(1.8, 0.0)), "beside it");
        assert!(tested.iter().all(|at| before.slot(*at).is_none()));
        let on_top = shown(&mut rig, HelperDepth::OnTop);
        assert!(on_top.contains(&pixel(0.0, 0.0)), "through the cube");
        assert!(on_top.contains(&pixel(1.8, 0.0)));
    });
}

/// Each kind is drawn where it is, and nowhere else. Fault to see failing: the edges of a box along
/// one axis alone; the circles of a sphere around the origin.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn each_kind_of_aid_is_drawn_at_its_place() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        let view = rig.open_view(0, ViewKind::Editor, perspective(), CameraPlace::default());
        rig.settle();
        let before = rig.seen(0, view);
        let handle = HelperItem {
            widths: [0.4, 0.4],
            ..item([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0])
        };
        // Its shaft is as wide to its end: the second width is not read.
        let arrow = HelperItem {
            widths: [6.0, 0.0],
            ..item([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0])
        };
        // Each with a place it covers and one it leaves.
        let cases = [
            (
                HelperKind::Boxes,
                item([-1.0, -1.0, 0.0], [1.0, 1.0, 0.0]),
                [(1.0, 0.0), (0.0, 1.0)],
                (0.0, 0.0),
            ),
            (
                HelperKind::Spheres,
                item([0.0; AXES], [0.0, 1.0, 0.0]),
                [(0.0, 0.5), (-0.707, 0.707)],
                (0.4, 0.4),
            ),
            (
                HelperKind::Arrows,
                arrow,
                [(0.4, 0.09), (0.9, 0.0)],
                (0.0, 0.3),
            ),
            (
                HelperKind::Handles,
                handle,
                [(0.0, 0.15), (0.0, -0.15)],
                (0.0, 0.3),
            ),
        ];
        for (kind, item, covered, left) in cases {
            let batch = batch(kind, HelperDepth::OnTop, item, [0.0; AXES]);
            let after = with(&mut rig, view, &[batch]);
            let shown = inked(&before, &after);
            for (x, y) in covered {
                let [column, row] = pixel(x, y);
                let near = |at: &&[u32; EXTENT_AXES]| {
                    at[0].abs_diff(column) <= 1 && at[1].abs_diff(row) <= 1
                };
                assert!(shown.iter().any(|at| near(&at)), "{kind:?} at {x}, {y}");
            }
            let (x, y) = left;
            assert!(!shown.contains(&pixel(x, y)), "{kind:?} not at {x}, {y}");
        }
    });
}

/// Ten thousand kilometres from the origin of the world, a line covers the same pixels. Fault to see
/// failing: the low part of the origin of a batch forgotten.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn aids_stay_in_place_far_from_the_origin() {
    within_limit(|| {
        let shown = |eye: [f64; AXES]| {
            let mut rig = open(wide())?;
            let place = CameraPlace::new(WorldPosition::from_array(eye), Quat::IDENTITY);
            let view = rig.open_view(0, ViewKind::Editor, perspective(), place);
            rig.settle();
            let before = rig.seen(0, view);
            let line = item([-1.0, -0.6, 0.0], [1.0, 0.7, 0.0]);
            let batch = batch(HelperKind::Lines, HelperDepth::Tested, line, eye);
            let after = with(&mut rig, view, &[batch]);
            Some(inked(&before, &after).len())
        };
        let (Some(near), Some(far)) = (shown([0.0; AXES]), shown([1.0e7 + 0.3, -2.0e6, 1.0e7]))
        else {
            return;
        };
        assert!(near > 100, "{near}");
        assert!(near.abs_diff(far) * 50 <= near, "{near}, {far}");
    });
}
