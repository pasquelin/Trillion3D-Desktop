//! What switches the passes of a view off and on again, on the reference device: the facts of the
//! processor alone (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.17).

use std::sync::Arc;

use t3dd_base::test_support::within_limit;
use t3dd_gpu::QueueRole;
use t3dd_gpu::test_support::export_texture;
use t3dd_math::{Quat, WorldPosition};
use t3dd_render_graph::{PassDecision, PassSetBuilder};

use super::image_tests::{fill, open, passes, reference};
use super::rig::{Rig, Rules, unrun};
use crate::error::RenderError;
use crate::scene::intake::ran;
use crate::view::camera::CameraPlace;
use crate::view::desc::{ViewKind, ViewOutputId};
use crate::view::hooks::{SectionHook, ViewFacts, ViewSection};
use crate::view::resources::ViewResources;

/// Fixed (test): the beginning of the names of every pass of the render.
pub(super) const EVERY: &str = "render_";
/// Fixed (test): the visibility buffer of each view.
const RASTER: &str = "render_raster_instances";
/// Fixed (test): the images of a view at rest.
pub(super) const STILL: u32 = 100;

/// The passes of the output `rank` whose name begins by `name` that reached the card.
pub(super) fn submitted(rig: &Rig, rank: usize, name: &str) -> usize {
    passes(rig, rank, name)
        .iter()
        .filter(|decision| !matches!(decision, Some(PassDecision::Skip(_)) | None))
        .count()
}

/// Draws an image of the output `rank` that nothing new comes with.
#[track_caller]
pub(super) fn still(rig: &mut Rig, rank: usize) {
    let end = rig.image(rank, &[]);
    assert!(end.is_some_and(ran), "the output {rank}: {end:?}");
}

/// Puts the camera of `view` `x` metres from the origin.
pub(super) fn look_from(rig: &mut Rig, view: ViewOutputId, x: f64) {
    let place = CameraPlace::new(WorldPosition::from_array([x, 0.0, 0.0]), Quat::IDENTITY);
    rig.cameras.insert(view.raw().to_word(), place);
    rig.serve();
}

/// A view that has nothing new to show submits none of the passes of the render, image after image,
/// and its images allocate nothing; an object that moves draws one image with all of them, then
/// nothing again; the camera and the light do too. Faults to see failing: the passes declared
/// without their switch; the version of the scene left out of the facts.
#[test]
fn still_view_submits_none_of_its_passes() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        for turn in 0..STILL {
            still(&mut rig, 0);
            assert_eq!(submitted(&rig, 0, EVERY), 0, "still image {turn}");
        }
        let (left, made) = rig.image_by_hand(0, &[]);
        assert!(left && made == 0, "{made} allocations");
        // Not played by the card: taken for lost, though it drew nothing.
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, EVERY), 0);

        let every = passes(&rig, 0, EVERY).len();
        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        assert_eq!(submitted(&rig, 0, EVERY), every, "an object moved");
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, EVERY), 0);

        look_from(&mut rig, view, 1.0);
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, RASTER), 1, "the camera moved");
        assert_eq!(
            submitted(&rig, 0, "render_scene"),
            0,
            "the scene is the same"
        );
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, EVERY), 0);

        rig.light.exposure += 1.0;
        rig.serve();
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, RASTER), 1, "the light changed");
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, EVERY), 0);
    });
}

/// The image a view names is one the commands read, `gpu.texture.export` first, still or not, whatever
/// draws the view. Fault seen failing: the colour of a view that no pass copies made without the use
/// of a copy, and the export refused by `gpu.usage_mismatch`.
#[test]
fn the_image_of_a_view_is_read_by_the_commands() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        still(&mut rig, 0);
        let texture = rig.views().texture(view);
        let texture = texture.unwrap_or_else(|| panic!("the view was drawn"));
        let file = export_texture(&rig.device, texture);
        assert!(file.as_ref().is_ok_and(|png| !png.is_empty()), "{file:?}");
    });
}

/// The switch reads nothing the card counted: with a card that says nothing back, a view is off as
/// soon as its image left, and an object that moves is drawn in the very image that brings it.
/// Fault to see failing: the view kept on until its counts are read.
#[test]
fn a_still_view_is_switched_off_by_processor_facts_only() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        rig.serve();
        let device = Arc::clone(&rig.device);
        let main = device.queues().native(QueueRole::Main);
        reference(&device).hold_queue(main, true);
        rig.card_held = true;
        let read = rig.counts.clone();
        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        assert_eq!(submitted(&rig, 0, RASTER), 1);
        rig.serve();
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, RASTER), 0, "its counts are not back");
        assert_eq!(rig.counts.len(), read.len());
        assert_eq!(
            rig.counts.first().map(|(_, image, _)| *image),
            read.first().map(|(_, image, _)| *image),
            "the card says nothing"
        );
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, u64::MAX);
        rig.card_held = false;
        rig.serve();
        let back = rig.move_to(1, [1.0, 0.0, -8.0]);
        assert!(rig.image(0, &[back]).is_some_and(ran));
        assert_eq!(submitted(&rig, 0, RASTER), 1, "drawn at once");
    });
}

/// While a view is off, what it keeps from one image to the next stays that of its last image: the
/// texture of its colour, the number of the image that wrote it, its counts; they go on with the
/// next image it draws. Fault to see failing: the last pass of the view left out of its switch.
#[test]
fn view_histories_do_not_advance_while_the_view_is_off() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        rig.serve();
        let kept = |rig: &Rig| {
            let shown = rig.views();
            (
                shown.texture(view),
                rig.board.image(view).map(|image| image.timeline),
                rig.counts.first().map(|(_, image, _)| *image),
            )
        };
        let before = kept(&rig);
        assert!(before.0.is_some() && before.2.is_some());
        for _ in 0..STILL {
            still(&mut rig, 0);
        }
        rig.serve();
        assert_eq!(kept(&rig), before);
        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        rig.serve();
        let after = kept(&rig);
        assert_eq!(after.0, before.0, "the same texture, written again");
        assert!(after.2 > before.2, "a new image counted");
    });
}

/// Of two views on one output, the one that moves is drawn alone; of two outputs that show one
/// scene, what one carries the other draws too, then both rest. Faults to see failing: one switch
/// for all the views; the scene carried by another output not seen.
#[test]
fn each_view_is_drawn_for_its_own_facts() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules {
            outputs: 2,
            ..Rules::default()
        });
        fill(&mut rig, 4);
        let first = open(&mut rig, 0, ViewKind::Main);
        open(&mut rig, 0, ViewKind::Editor);
        open(&mut rig, 1, ViewKind::Main);
        rig.settle();
        for rank in 0..2 {
            still(&mut rig, rank);
            still(&mut rig, rank);
            assert_eq!(submitted(&rig, rank, EVERY), 0);
        }
        look_from(&mut rig, first, 1.0);
        still(&mut rig, 0);
        assert_eq!(passes(&rig, 0, RASTER).len(), 2);
        assert_eq!(submitted(&rig, 0, RASTER), 1);

        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        assert_eq!(submitted(&rig, 0, RASTER), 2);
        still(&mut rig, 1);
        assert_eq!(submitted(&rig, 1, RASTER), 1, "carried by the other output");
        for _ in 0..2 {
            still(&mut rig, 0);
            still(&mut rig, 1);
        }
        assert_eq!(
            (submitted(&rig, 0, EVERY), submitted(&rig, 1, EVERY)),
            (0, 0)
        );
    });
}

/// A hook that says its passes rest, and declares none.
struct RestingHook;

impl SectionHook for RestingHook {
    fn section(&self) -> ViewSection {
        ViewSection::Export
    }

    fn rests(&self) -> bool {
        true
    }

    fn declare(
        &self,
        _view: &ViewFacts,
        _resources: &ViewResources,
        _set: &mut PassSetBuilder,
    ) -> Result<(), RenderError> {
        Ok(())
    }
}

/// A view with a hook that says nothing of itself is drawn at each image, and `render.status` names
/// the passes it keeps on; one whose hooks rest is off like another. Fault to see failing: the view
/// switched off under a hook that reads what the render does not know.
#[test]
fn a_hook_that_draws_at_each_image_keeps_its_view_on() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let _ = rig.hooks.add(Box::new(RestingHook));
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        still(&mut rig, 0);
        assert_eq!(submitted(&rig, 0, EVERY), 0);
        assert!(crate::commands::always_recorded(&rig.hooks).is_empty());
        let copies = unrun(&rig.device).views.shade_plain;
        rig.watch(copies);
        rig.settle();
        for _ in 0..3 {
            still(&mut rig, 0);
            assert_eq!(submitted(&rig, 0, RASTER), 1);
        }
        assert_eq!(crate::commands::always_recorded(&rig.hooks).len(), 3);
    });
}
