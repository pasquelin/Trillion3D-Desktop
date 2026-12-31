//! The aids of the views on the reference device: what the processor decides, records and sends. What
//! a shader draws is tested by `sealed_tests`.

use t3dd_base::test_support::{allocations_of, within_limit};
use t3dd_math::{Vec3, WorldPosition};
use t3dd_render_graph::{PassDecision, SkipReason};

use super::rig::{Rig, Rules};
use crate::error::RenderError;
use crate::helpers::batch::HelperStyle;
use crate::helpers::given::HelperRules;
use crate::helpers::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};
use crate::scene::intake::ran;
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::{ViewKind, ViewOutputId};

/// Fixed (test): the passes of the aids of the first view.
const SEND: &str = "render_helpers_send";
const DRAW: &str = "render_helpers_draw";
/// Fixed (test): the images that give every list its room.
const WARM: u32 = 4;
/// Fixed (test): what a pass that has nothing to do does.
const OFF: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::NotDue));

/// A grid, a line, and the shaft of a handle over everything.
fn batches() -> [HelperBatch; 3] {
    let item = HelperItem {
        to: Vec3::X,
        color: [255, 128, 0, 255],
        ..HelperItem::default()
    };
    let handle = HelperItem {
        widths: [0.02, 0.02],
        ..item
    };
    [
        HelperBatch {
            kind: HelperKind::Grid,
            ..HelperBatch::default()
        },
        HelperBatch {
            items: vec![item],
            origin: WorldPosition::from_array([0.0, 0.0, -5.0]),
            ..HelperBatch::default()
        },
        HelperBatch {
            kind: HelperKind::Handles,
            depth: HelperDepth::OnTop,
            items: vec![handle],
            ..HelperBatch::default()
        },
    ]
}

/// A rig that shows an empty world in one view.
fn rig() -> (Rig, ViewOutputId) {
    let mut rig = Rig::reference(Rules::default());
    let view = rig.open_view(
        0,
        ViewKind::Editor,
        Projection::default(),
        CameraPlace::default(),
    );
    rig.settle();
    (rig, view)
}

/// What the pass `name` did at the last image; `None` when the form has none.
fn decision(rig: &Rig, name: &str) -> Option<PassDecision> {
    let passes = rig.decisions(0);
    let (_, decision) = passes.into_iter().find(|(pass, _)| pass == name)?;
    decision
}

/// Makes `batches` the aids of `view`.
fn give(rig: &Rig, view: ViewOutputId, batches: &[HelperBatch]) {
    assert_eq!(rig.views().set_helpers(view, batches), Ok(()));
}

/// A view without an aid has no pass for them; it has them with the first one, and none again once
/// the last one left. Fault to see failing: the passes declared for every view.
#[test]
fn a_view_without_an_aid_has_no_pass_for_them() {
    within_limit(|| {
        let (mut rig, view) = rig();
        let has = |rig: &Rig| rig.decisions(0).iter().any(|(pass, _)| pass == DRAW);
        assert!(!has(&rig));
        give(&rig, view, &batches());
        rig.settle();
        assert!(has(&rig));
        give(&rig, view, &[]);
        rig.settle();
        assert!(!has(&rig));
    });
}

/// An output says it draws the aids of its views once its passes do, and no longer when the card
/// refuses their shaders. Fault seen failing: the aids said drawn as soon as they are given.
#[test]
fn an_output_says_whether_the_aids_are_drawn() {
    within_limit(|| {
        let (mut rig, view) = rig();
        assert!(!rig.report_of(0).helpers, "none given");
        give(&rig, view, &batches());
        assert!(!rig.report_of(0).helpers, "given, not drawn yet");
        rig.settle();
        assert!(rig.report_of(0).helpers);
        rig.refuse_helpers();
        rig.settle();
        assert!(!rig.report_of(0).helpers, "the view alone is drawn");
    });
}

/// Another light, as the settings give it: the view is drawn again, its aids the same.
fn relight(rig: &mut Rig) {
    rig.light.exposure += 1.0;
    rig.serve();
}

/// Batches that do not change, given again before each image or not, keep the tape of their draws and
/// send nothing while the view is drawn, and switch nothing on in a still view; one that changes is
/// drawn at the next image, by the same form. Faults to see failing: the stamp of the draws that
/// always records; the version of the aids left out of the facts of the view.
#[test]
fn unchanged_helper_batch_keeps_its_tape() {
    within_limit(|| {
        let (mut rig, view) = rig();
        let mut held = batches();
        give(&rig, view, &held);
        rig.settle();
        let compiled = rig.compiled(0);
        for turn in 0..WARM * 2 {
            relight(&mut rig);
            give(&rig, view, &held);
            assert!(rig.image(0, &[]).is_some_and(ran));
            assert_eq!(decision(&rig, SEND), OFF);
            if turn >= WARM {
                assert_eq!(decision(&rig, DRAW), Some(PassDecision::Reuse));
            }
        }
        for _ in 0..WARM {
            give(&rig, view, &held);
            assert!(rig.image(0, &[]).is_some_and(ran));
            assert_eq!([SEND, DRAW].map(|pass| decision(&rig, pass)), [OFF; 2]);
        }
        held[1].items[0].to = Vec3::Y;
        give(&rig, view, &held);
        assert!(rig.image(0, &[]).is_some_and(ran));
        assert_eq!(decision(&rig, SEND), Some(PassDecision::Record));
        assert_eq!(decision(&rig, DRAW), Some(PassDecision::Record));
        rig.settle();
        assert_eq!(decision(&rig, DRAW), OFF);
        assert_eq!(rig.compiled(0), compiled, "nothing compiled");
    });
}

/// Neither who gives the same batches at each image nor the images allocate. Fault to see failing:
/// the batches encoded in a list of their own at each image.
#[test]
fn aids_at_rest_allocate_nothing() {
    within_limit(|| {
        let (mut rig, view) = rig();
        let held = batches();
        give(&rig, view, &held);
        rig.settle();
        let views = rig.views();
        for turn in 0..WARM * 2 {
            let mut given = Ok(());
            let made = allocations_of!(|| {
                given = views.set_helpers(view, &held);
            });
            assert_eq!((given, made), (Ok(()), 0), "turn {turn}");
            relight(&mut rig);
            let (left, made) = rig.image_by_hand(0, &[]);
            assert!(left, "turn {turn}: recorded whole");
            if turn >= WARM {
                assert_eq!(made, 0, "turn {turn}");
            }
            rig.settle();
        }
    });
}

/// Aids lost with two images in a row, shorter ones given between, are sent whole when they are given
/// again. Fault to see failing: the bytes past the shorter ones kept in the copy of the processor.
#[test]
fn aids_lost_twice_are_sent_when_they_come_back() {
    within_limit(|| {
        let (mut rig, view) = rig();
        let all = batches();
        give(&rig, view, &all[..1]);
        rig.settle();
        for lost in [&all[..], &all[..1]] {
            give(&rig, view, lost);
            assert!(rig.image(0, &[]).is_some_and(ran));
            // An image without a head: the next head does not know how the one that sent them ended,
            // and takes it for lost.
            assert!(rig.passes(0).is_some_and(ran));
        }
        rig.settle();
        assert!(rig.image(0, &[]).is_some_and(ran));
        assert_eq!(decision(&rig, SEND), OFF);
        give(&rig, view, &all);
        assert!(rig.image(0, &[]).is_some_and(ran));
        assert_eq!(decision(&rig, SEND), Some(PassDecision::Record));
    });
}

/// Batches past the room of a view are refused, and those before stay; once the setting gives more
/// room, they are drawn. Fault to see failing: a card kept at its first room.
#[test]
fn more_room_is_another_card() {
    within_limit(|| {
        let (mut rig, view) = rig();
        let set = |rig: &Rig, capacity| {
            let rules = HelperRules {
                capacity,
                line_width_px: 2.0,
                grid: GridLines::USUAL,
                style: HelperStyle::USUAL,
            };
            rig.board.with(|table| table.set_helper_rules(rules));
        };
        set(&rig, 8);
        give(&rig, view, &batches()[..1]);
        rig.settle();
        let refused = rig.views().set_helpers(view, &batches());
        assert_eq!(refused, Ok(()), "eight records hold them");
        let mut more = batches();
        more[1].items.push(HelperItem::default());
        let refused = rig.views().set_helpers(view, &more);
        assert_eq!(refused, Err(RenderError::HelpersFull { most: 8 }));
        set(&rig, 64);
        give(&rig, view, &more);
        rig.settle();
        // A card that had kept its first room would take none of these batches, nor of the next ones.
        more[2].items[0].to = Vec3::Y;
        give(&rig, view, &more);
        assert!(rig.image(0, &[]).is_some_and(ran));
        assert_eq!(decision(&rig, SEND), Some(PassDecision::Record));
        assert_eq!(decision(&rig, DRAW), Some(PassDecision::Record));
    });
}
