//! The images on the reference device: what the processor decides, records and sends. What a shader
//! writes is tested by `sealed_tests`.

use core::ops::Range;
use std::sync::Arc;

use t3dd_base::NanoDuration;
use t3dd_base::test_support::{
    TEST_PAUSE, TEST_WAIT_LIMIT, allocations_of, name_key, until_within, within_limit,
};
use t3dd_frame::publish::TransformRecord;
use t3dd_gpu::reference::ReferenceDevice;
use t3dd_gpu::{EXTENT_AXES, GpuDevice, QueueRole};
use t3dd_math::{Quat, WorldPosition};
use t3dd_present::PaintedLayer;
use t3dd_render_graph::{
    DeclaredResource, ImageLoss, PassContext, PassDecision, PassRecord, PassSetBuilder, RecordFault,
};

use super::output::BoundView;
use super::rig::{LOST_IMAGES, Object, Rig, Rules, Step, unrun};
use crate::component::{MeshShape, MeshSource, RenderedMesh};
use crate::error::RenderError;
use crate::scene::intake::{SceneRules, ran};
use crate::scene::model::SceneCounts;
use crate::scene::table::Place;
use crate::settings::RenderSceneSettings;
use crate::shaders::generated::PlacementMove;
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::{ViewKind, ViewOutputId};
use crate::view::hooks::{SectionHook, ViewFacts, ViewSection};
use crate::view::pane::{Pane, PaneView};
use crate::view::resources::ViewResources;

/// Fixed (test): the pass of the plain light of the first view.
pub(super) const PLAIN_LIGHT: &str = "render_shade_plain";
/// Fixed (test): the pass that copies the records of the steps.
const UPLOAD: &str = "render_scene_upload";

/// The object of index `index`, one metre from the one before.
fn object(index: u32) -> Object {
    Object::new(RenderedMesh::default(), [f64::from(index), 0.0, -8.0])
}

/// Fixed (test): the points of service without an image: more than the arrays of a growth take.
const MOST_TURNS: usize = 16;

/// Fills the world with `count` objects.
pub(super) fn fill(rig: &mut Rig, count: u32) {
    for index in 0..count {
        let _ = rig.add(index, object(index));
    }
}

/// Opens a view of `kind` on the output `rank`, at the origin.
pub(super) fn open(rig: &mut Rig, rank: usize, kind: ViewKind) -> ViewOutputId {
    rig.open_view(rank, kind, Projection::default(), CameraPlace::default())
}

/// The passes of the output `rank` whose name begins by `name`.
pub(super) fn passes(rig: &Rig, rank: usize, name: &str) -> Vec<Option<PassDecision>> {
    rig.decisions(rank)
        .into_iter()
        .filter(|(pass, _)| pass.starts_with(name))
        .map(|(_, decision)| decision)
        .collect()
}

/// The records of placement the image under way carries.
fn carried(rig: &Rig) -> u32 {
    rig.shared()
        .link
        .lots
        .read(|lot| lot.plan.records())
        .unwrap_or_else(|| panic!("nobody changes the lot"))
}

/// Four views on two outputs take one copy of a record of 64 bytes: the first output that shows the
/// step carries it, the other finds it applied, and each output has one pass that copies. Fault to
/// see failing: the copy made for each view.
#[test]
fn a_step_is_copied_once_whatever_the_views() {
    within_limit(|| {
        const MOVED: u32 = 10;
        let mut rig = Rig::reference(Rules {
            outputs: 2,
            ..Rules::default()
        });
        fill(&mut rig, 16);
        for rank in 0..2 {
            open(&mut rig, rank, ViewKind::Main);
            open(&mut rig, rank, ViewKind::Editor);
        }
        rig.settle();
        let mut step = Step::default();
        for index in 0..MOVED {
            let moved = rig.move_to(index, [f64::from(index), 1.0, -8.0]);
            step.placements.extend(moved.placements);
        }
        let number = rig.last_step() + 1;
        let steps = [step];
        rig.head(0, &steps);
        let first = carried(&rig);
        assert!(rig.passes(0).is_some_and(ran));
        rig.head_from(1, number, &steps);
        let second = carried(&rig);
        assert!(rig.passes(1).is_some_and(ran));
        assert_eq!((first, second), (MOVED, 0));
        assert_eq!(size_of::<TransformRecord>(), 64);
        for rank in 0..2 {
            assert_eq!(passes(&rig, rank, UPLOAD).len(), 1);
        }
    });
}

/// A step larger than the room of an image loses records; the complete publication it asks puts
/// every object in its place once the room has grown, and an object destroyed during the lost step
/// is not in the scene. Fault to see failing: the publication not asked, the wait ends at its limit.
#[test]
fn a_step_too_large_is_repaired_by_a_complete_publication() {
    within_limit(|| {
        const OBJECTS: u32 = 20_000;
        const GONE: u32 = 3;
        let mut rig = Rig::reference(Rules {
            // The smallest units; blocks that a graph of tests holds.
            scene: RenderSceneSettings {
                block_slots: 4_096,
                upload_unit_slots: 256,
                ..RenderSceneSettings::default()
            },
            ..Rules::default()
        });
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let before = rig.republished;
        let mut step = rig.remove(GONE);
        for index in 8..OBJECTS {
            let mut added = rig.add(index, object(index));
            step.rows.append(&mut added.rows);
            step.added.append(&mut added.added);
        }
        rig.head(0, core::slice::from_ref(&step));
        let lost = rig.shared().link.lots.read(|lot| lot.plan.lost());
        assert!(lost.is_some_and(|lost| lost > 0), "the step is too large");
        let _ = rig.passes(0);
        rig.settle();
        assert!(rig.republished > before, "published again, whole");
        assert_eq!(rig.whole_sent, Some((OBJECTS - 1, 0)));
        rig.with_scene(|scene| {
            assert_eq!(scene.model.instances(), OBJECTS - 1);
            assert!(!matches!(scene.model.place(GONE), Place::Slot(_)));
            for index in (0..OBJECTS).filter(|index| *index != GONE) {
                assert!(matches!(scene.model.place(index), Place::Slot(_)));
            }
        });
    });
}

/// A slot the reserve only lent is gone after its image: that image lost, the next one still carries
/// its records, copied in the lot by the head that read them, and no complete publication is asked.
/// Fault to see failing: the lot emptied by an image that did not leave.
#[test]
fn a_step_of_a_lost_image_is_carried_by_the_next_one() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let before = rig.republished;
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        // The head runs, the image never leaves; the step is given back with its slot.
        rig.head(0, &[moved]);
        assert_eq!(carried(&rig), 1);
        rig.head(0, &[]);
        assert_eq!(carried(&rig), 1, "kept for the image that leaves");
        assert!(rig.passes(0).is_some_and(ran));
        rig.head(0, &[]);
        assert_eq!(carried(&rig), 0, "the card has it");
        rig.serve();
        assert_eq!(rig.republished, before);
        assert_eq!(rig.scene_counts().lost, SceneCounts::default().lost);
    });
}

/// The changes of the scene count once, with the image whose passes record them, not with one that
/// brings nothing. Faults to see failing: counted by no pass; counted again by each image.
#[test]
fn an_output_counts_each_change_once() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let settled = rig.changes_brought(0);
        assert!(settled >= 8, "each instance came");
        let added = rig.add(8, object(8));
        rig.head(0, &[added]);
        assert_eq!(rig.changes_brought(0), settled, "no pass has run");
        assert!(rig.passes(0).is_some_and(ran));
        assert_eq!(rig.changes_brought(0), settled + 1);
        rig.head(0, &[]);
        let _ = rig.passes(0);
        assert_eq!(rig.changes_brought(0), settled + 1);
    });
}

/// The end of the image that carries the scene is said to nobody: the point of service comes back
/// until it reads it, then rests. Fault to see failing: the first arrays there and nothing that
/// reads them, a view empty until something else asks a service.
#[test]
fn the_service_comes_back_until_the_image_that_carries_the_scene_ended() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        rig.head(0, &[moved]);
        rig.serve();
        assert!(rig.comes_back, "under way");
        assert!(!rig.wants_image, "a second image would bring nothing");
        assert!(rig.passes(0).is_some_and(ran));
        rig.serve();
        assert_eq!(carried(&rig), 0, "read at the point of service");
        assert!(!rig.comes_back, "at rest");
    });
}

/// The image that carries the scene never ends, lost: past the first wait, another image is asked and
/// the point of service comes back no more by itself. Faults to see failing: a service every
/// millisecond for ever, in a window out of sight; no image asked, a change never seen.
#[test]
fn an_image_that_never_ends_is_carried_by_another() {
    within_limit(|| {
        let usual = RenderSceneSettings::default();
        // The longest wait may be the first one.
        for retry_most_ms in [usual.retry_most_ms, usual.retry_least_ms] {
            let mut rig = Rig::reference(Rules::default());
            fill(&mut rig, 8);
            open(&mut rig, 0, ViewKind::Main);
            rig.settle();
            let rules = SceneRules::of(&RenderSceneSettings {
                retry_most_ms,
                ..RenderSceneSettings::default()
            });
            let _ = rig.shared().scene.with(|scene| scene.set_rules(&rules));
            let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
            rig.head(0, &[moved]);
            rig.serve();
            assert!(rig.comes_back, "under way");
            rig.now_ns += NanoDuration::from_millis(usual.retry_most_ms.into()).0;
            rig.serve();
            assert!(!rig.comes_back, "no more by itself");
            assert!(rig.wants_image, "another carries it");
            rig.serve();
            assert!(!rig.comes_back && !rig.wants_image, "asked once a wait");
            let _ = rig.image(0, &[]);
            rig.settle();
            assert_eq!(carried(&rig), 0, "carried by the next one");
        }
    });
}

/// The point of service holds the scene as the head of an image comes: the steps of that image are
/// published again, whole. Fault to see failing: nothing noted, the object never moves.
#[test]
fn a_head_that_misses_the_scene_is_published_again() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let before = rig.republished;
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        missed_head(&mut rig, &[moved]);
        assert_eq!(carried(&rig), 0, "the head did not reach the scene");
        let _ = rig.passes(0);
        rig.settle();
        assert_eq!(rig.republished, before + 1);
    });
}

/// Whether the scene takes the image that carried its lot for one that left with everything.
fn arrived(rig: &Rig) -> bool {
    rig.with_scene(|scene| {
        let link = &rig.shared().link;
        link.lots.read(|lot| scene.has_arrived(lot, link))
    })
    .unwrap_or_else(|| panic!("nobody changes the lot"))
}

/// The head of an image of the first output, given `steps`, while the point of service holds the
/// scene.
fn missed_head(rig: &mut Rig, steps: &[Step]) {
    let shared = Arc::clone(rig.shared());
    assert_eq!(shared.scene.with(|_| rig.head(0, steps)), Some(()));
}

/// An image whose head missed the scene says nothing of the one that carried its lot, which left.
/// Fault to see failing: the end of the last image read, whichever it is.
#[test]
fn an_image_that_missed_the_scene_leaves_the_one_before_arrived() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        assert!(arrived(&rig));
        for _ in 0..2 {
            // Begun, then lost: no pass is played for the second one.
            missed_head(&mut rig, &[]);
            assert!(arrived(&rig));
        }
        assert!(rig.passes(0).is_some_and(ran));
        assert!(arrived(&rig));
    });
}

/// The passes of an image whose head missed the scene read the lot of the one before: the point of
/// service leaves it to the head of the next image. Fault to see failing: the lot taken alone as soon
/// as the image that carried it is over.
#[test]
fn a_lot_read_by_an_image_that_missed_the_scene_is_left_to_the_next_head() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        missed_head(&mut rig, &[]);
        assert_eq!(settled_during_a_pass(&rig), Some(Some(true)));
        assert!(rig.passes(0).is_some_and(ran));
        rig.head(0, &[]);
        assert_eq!(carried(&rig), 0, "the card has it");
    });
}

/// What a point of service answers while a pass reads the lot: `true` when it asked nothing of it.
fn settled_during_a_pass(rig: &Rig) -> Option<Option<bool>> {
    let shared = rig.shared();
    shared.link.lots.read(|_| {
        shared
            .scene
            .with(|scene| scene.settle_beside_the_images(&shared.link))
    })
}

/// An image without a head, its output reading the scene no more, says nothing of the one that
/// carried the lot. Fault to see failing: the end of any image begun since taken for that one's.
#[test]
fn an_image_without_a_head_is_not_taken_for_the_one_before() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        assert!(arrived(&rig));
        assert!(rig.passes(0).is_some_and(ran));
        assert!(!arrived(&rig), "how that one ended is not known any more");
    });
}

/// The first image of larger arrays misses the scene: it would send none of them and read them all.
/// It is given up, and so is the next one that misses it too, without a blame of the graph, which
/// two would end; then the whole world shows. Faults to see failing: arrays the card never had read
/// by the passes, or their refusal counted as a fault of the graph.
#[test]
fn arrays_the_card_never_had_are_not_read() {
    within_limit(|| {
        const OBJECTS: u32 = 200;
        // Fixed (test): the arrays asked, made, named, then declared.
        const SERVICES: u32 = 8;
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let given = rig.given;
        let steps: Vec<Step> = (8..OBJECTS)
            .map(|index| rig.add(index, object(index)))
            .collect();
        rig.head(0, &steps);
        for _ in 0..SERVICES {
            rig.serve();
        }
        assert!(rig.given > given, "the larger arrays are declared");
        let readable = |rig: &Rig| {
            rig.with_scene(|scene| scene.card.declared().is_some_and(|held| held.is_readable()))
        };
        assert!(!readable(&rig));
        for _ in 0..2 {
            missed_head(&mut rig, &[]);
            let lost = rig.passes(0).and_then(|end| end.lost);
            assert_eq!(lost, Some(ImageLoss::Retaken));
            assert!(!readable(&rig));
        }
        rig.settle();
        assert!(readable(&rig));
    });
}

/// The stage of an output without a window plays its first image before the consumer of the scene is
/// inscribed: without a head, it sends none of the arrays, which nobody would know sent; then the
/// whole world shows. Fault to see failing: the head taken for one that reached the
/// scene before any came, the scene stays empty for ever.
#[test]
fn an_image_before_the_first_head_sends_nothing() {
    within_limit(|| {
        // Fixed (test): the arrays asked, made, declared, their graph compiled.
        const SERVICES: u32 = 8;
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        let end = (0..SERVICES).find_map(|_| {
            rig.serve();
            rig.passes(0)
        });
        let lost = end.map(|end| end.lost);
        assert_eq!(lost, Some(Some(ImageLoss::Retaken)));
        rig.settle();
    });
}

/// A step of `count` entities the scene does not hold, a light or a camera each: records for the
/// room of an image, nothing for the scene.
fn crowd(count: u32) -> Step {
    const FIRST: u32 = 1_000;
    Step {
        placements: (FIRST..FIRST + count)
            .map(|index| object(index).record(index))
            .collect(),
        ..Step::default()
    }
}

/// The room of an image grows twice in a row: the passes that follow the first growth, whose images
/// never left yet, are older than what the second one brings, and those that know it compile for a
/// long time. The images lost meanwhile do not count against the passes: they are not given up.
/// Fault to see failing: every image lost for newer arrays blamed, `render_graph.trial.lost_images`
/// reached and the form on trial given up.
#[test]
fn a_long_compilation_after_two_growths_gives_no_form_up() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules {
            // The records go through a buffer of the declared room.
            unified: Some(false),
            ..Rules::default()
        });
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let (given, compiled) = (rig.given, rig.compiled(0));
        rig.head(0, &[crowd(200)]);
        rig.serve();
        assert_eq!((rig.given, rig.compiled(0)), (given + 1, compiled + 1));
        // On trial from here: none of its images leaves before the room grows again.
        rig.compilations_held = true;
        rig.head(0, &[crowd(800)]);
        rig.serve();
        assert_eq!((rig.given, rig.compiled(0)), (given + 2, compiled + 1));
        for _ in 0..=LOST_IMAGES {
            rig.head(0, &[crowd(800)]);
            let lost = rig.passes(0).and_then(|end| end.lost);
            assert_eq!(lost, Some(ImageLoss::Retaken));
            assert!(!rig.gives_up(0), "the passes that follow are on their way");
        }
        rig.compilations_held = false;
        rig.settle();
        assert!(rig.compiled(0) > compiled + 1);
    });
}

/// A name without a place waits for the arrays an image brings: the point of service does not come
/// back by itself for it while no image comes, a window hidden; every name is there once they come.
/// Fault to see failing: a turn asked every millisecond for as long as a name waits.
#[test]
fn a_name_without_a_place_asks_no_service_by_itself() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 1);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let names = rig.rules.scene.block_slots;
        for name in 0..names {
            let shape = MeshShape::sphere(1.0);
            assert_eq!(rig.named.set(name_key(&format!("n{name}")), shape), Ok(()));
        }
        // What the point of service does by itself: the arrays made, then an image awaited.
        for _ in 0..MOST_TURNS {
            rig.serve();
        }
        assert!(rig.wants_image, "the arrays wait for an image");
        assert!(!rig.comes_back, "nothing to do before it");
        rig.settle();
        let named = rig.with_scene(|scene| {
            let meshes = scene.model.meshes().iter();
            meshes.filter(|(_, mesh)| mesh.name().is_some()).count()
        });
        assert_eq!(t3dd_base::saturated_u32(named), names);
    });
}

/// A heavy load: more objects arrive at once than a region of the upload ring holds of their first
/// placements, and the ring is slow to grow, a load in the background holding its buffer. The images
/// lost meanwhile count against no form, the passes that know the new room stay, and the world is
/// drawn whole once the ring grew. Fault seen failing: `gpu.upload_full` blamed, the form on trial
/// given up; then, on a card with its own memory, the one before too, its buffer of records too short
/// for the lot, by `render.scene_replaced`, and nothing left to draw (#381).
#[test]
fn a_heavy_load_gives_no_form_up_while_the_ring_grows() {
    for unified in [true, false] {
        heavy_load(unified);
    }
}

/// The heavy load above, the records of a step read in the ring itself when the memory is `unified`,
/// else through a buffer of the room the form declared.
fn heavy_load(unified: bool) {
    within_limit(move || {
        const REGION: u64 = 1 << 20;
        const OBJECTS: u32 = 140_000;
        // The images looked at: enough for the arrays to grow, then for more losses than a form may
        // have.
        const IMAGES: u32 = LOST_IMAGES * 4;
        let mut rig = Rig::reference(Rules {
            scene: RenderSceneSettings::default(),
            unified: Some(unified),
            upload_region_bytes: Some(REGION),
            ..Rules::default()
        });
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let device = Arc::clone(&rig.device);
        let ring = device.upload_ring();
        let (region, switched) = (ring.region_bytes(), ring.switched());
        let moves = u64::from(OBJECTS) * t3dd_base::saturated_u64(size_of::<PlacementMove>());
        assert!(moves > region, "the moves alone pass a region");
        let held = device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a background region: {error}"));
        fill(&mut rig, OBJECTS);
        let whole = rig.whole();
        let _ = rig.image(0, &[whole]);
        let mut waited = 0;
        for _ in 0..IMAGES {
            let asked = rig.republished;
            rig.serve();
            // The scene asks the world whole once it has the room for it.
            let steps: Vec<Step> = (rig.republished != asked)
                .then(|| rig.whole())
                .into_iter()
                .collect();
            let lost = rig.image(0, &steps).and_then(|end| end.lost);
            waited += u32::from(lost == Some(ImageLoss::NoReserve));
            assert!(
                !matches!(lost, Some(ImageLoss::PassFault | ImageLoss::CommandFault)),
                "a pass that waits is not at fault, and none is left out of an image: {lost:?}"
            );
        }
        assert!(waited > LOST_IMAGES, "{waited} images waited for the ring");
        assert_eq!(ring.switched(), switched, "held all along");
        drop(held);
        rig.settle();
        assert!(ring.region_bytes() > moves);
    });
}

/// A scene grows, then rests, while something still holds the passes before the growth, and with
/// them the arrays they name: the scheduler keeps a graph replaced until every worker rested, however
/// long. The point of service does not come back at once for them: they are looked at again further
/// and further apart (`Retry::look_again`), and given back at the first look after the last holder,
/// which is the scheduler or the test, whichever lets go last. Fault seen failing: an array still
/// held taken as work left, a turn asked every millisecond for ever (#237).
#[test]
fn an_array_held_by_a_replaced_graph_asks_no_service() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let before = rig
            .with_scene(|scene| scene.card.current().map(Arc::clone))
            .unwrap_or_else(|| panic!("the arrays of the scene"));
        let table = Arc::downgrade(&before.table);
        fill(&mut rig, 2_000);
        let whole = rig.whole();
        let _ = rig.image(0, &[whole]);
        rig.settle();
        rig.serve();
        assert!(!rig.comes_back, "nothing left to do, no image to come");
        assert!(table.upgrade().is_some(), "kept while it is held");
        drop(before);
        let given_back = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            rig.serve();
            table.upgrade().is_none()
        });
        assert!(given_back, "given back once nothing holds it");
    });
}

/// The room of an image grows, and the card refuses the passes that know it: those in force, older
/// than what the images bring, are to be given up after `render_graph.trial.lost_images` images. Once
/// the card takes passes again, the next growth draws. Fault to see failing: the passes excused for
/// ever once others are given, the image still without a word.
#[test]
fn passes_whose_next_ones_are_refused_are_given_up() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules {
            // The records go through a buffer of the declared room.
            unified: Some(false),
            ..Rules::default()
        });
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let (given, compiled) = (rig.given, rig.compiled(0));
        rig.graphs.faults.refused = Some(t3dd_render_graph::codes::MEMORY_OVER_BUDGET);
        rig.head(0, &[crowd(200)]);
        rig.serve();
        assert_eq!((rig.given, rig.compiled(0)), (given + 1, compiled));
        for _ in 0..LOST_IMAGES {
            assert!(!rig.gives_up(0));
            rig.head(0, &[crowd(200)]);
            let lost = rig.passes(0).and_then(|end| end.lost);
            assert_eq!(lost, Some(ImageLoss::PassFault));
        }
        assert!(rig.gives_up(0), "nothing follows them");
        // The memory is free again: the passes of the next growth are taken.
        rig.graphs.faults.refused = None;
        rig.head(0, &[crowd(800)]);
        rig.settle();
        assert!(rig.compiled(0) > compiled);
        assert!(!rig.gives_up(0));
    });
}

/// The image that carried the arrays lost, one whose head missed the scene reads the same lot: it
/// sends none of them, and does not make the scene take them for arrived. Fault to see failing: any
/// image begun since taken for the one that carried the lot, or the arrays sent by an image the
/// scene does not follow.
#[test]
fn an_image_that_missed_the_scene_sends_nothing_of_it() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let waits = |rig: &Rig| rig.with_scene(|scene| scene.card.waits());
        let added = rig.add(8, object(8));
        // The head runs, the image never leaves.
        rig.head(0, &[added]);
        assert!(waits(&rig));
        missed_head(&mut rig, &[]);
        assert!(rig.passes(0).is_some_and(ran));
        assert!(waits(&rig), "kept for an image the scene follows");
        assert!(!arrived(&rig));
        assert!(rig.image(0, &[]).is_some_and(ran));
        assert!(!waits(&rig));
        assert!(arrived(&rig));
    });
}

/// A complete publication is as large as the world of now makes it: an instance named as moved and
/// as added, a camera once. Fault to see failing: the instances counted once, and a publication the
/// ring does not hold asked for ever; or the size of the last one kept once the world is smaller.
#[test]
fn a_complete_publication_is_as_large_as_the_world() {
    within_limit(|| {
        const OBJECTS: u32 = 8;
        const CAMERA: u32 = 20;
        const RECORD: u64 = 64;
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, OBJECTS);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let mut whole = rig.whole();
        whole.added.clone_from(&whole.placements);
        whole.placements.push(object(CAMERA).record(CAMERA));
        rig.head(0, &[whole]);
        let bytes = |rig: &Rig| rig.with_scene(|scene| scene.whole_bytes());
        assert_eq!(bytes(&rig), (u64::from(OBJECTS) * 2 + 1) * RECORD);
        let gone = rig.remove(0);
        rig.head(0, &[gone]);
        assert_eq!(bytes(&rig), (u64::from(OBJECTS - 1) * 2 + 1) * RECORD);
    });
}

/// A mesh built between the head of an image and its end is not in the arrays that image sent: the
/// next one carries it. Fault to see failing: every change taken for sent when the image leaves.
#[test]
fn a_mesh_built_during_an_image_is_carried_by_the_next_one() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let ball = RenderedMesh {
            mesh: MeshSource::Shape(MeshShape::Sphere {
                radius: 0.3,
                segments: 8,
            }),
            ..RenderedMesh::default()
        };
        let added = rig.add(4, Object::new(ball, [0.0, 0.0, -5.0]));
        rig.head(0, &[added]);
        // The build is asked, the mesh is given its place, and this image sends its geometry.
        rig.serve();
        rig.serve();
        assert!(rig.passes(0).is_some_and(ran));
        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        rig.head(0, &[moved]);
        // The card has the geometry: the mesh is ready while the image of the move is under way.
        let before = rig.with_scene(|scene| scene.model.revision());
        rig.serve();
        assert_ne!(rig.with_scene(|scene| scene.model.revision()), before);
        assert!(rig.passes(0).is_some_and(ran));
        rig.head(0, &[]);
        assert!(rig.with_scene(|scene| scene.model.has_changes()));
        assert!(rig.passes(0).is_some_and(ran));
        rig.head(0, &[]);
        assert!(!rig.with_scene(|scene| scene.model.has_changes()));
    });
}

/// The point of service runs beside the images: the end of the image before is not that of the one
/// under way, whose steps stay. Fault to see failing: the last end read whatever its image.
#[test]
fn an_image_under_way_is_not_taken_for_over() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        rig.head(0, &[moved]);
        let link = Arc::clone(&rig.shared().link);
        let of = |lot: &crate::scene::lot::ImageLot| (lot.serial, lot.generation);
        let (serial, generation) = link.lots.read(of).unwrap_or_default();
        // The steps are recorded, the image has not ended.
        link.note_applied(serial, generation);
        rig.serve();
        assert_eq!(carried(&rig), 1);
        assert!(rig.passes(0).is_some_and(ran));
        rig.serve();
        assert_eq!(carried(&rig), 0);
    });
}

/// The passes of an image read its lot while the point of service runs beside them: it does not ask
/// for the lot alone before that image is over, for a pass that finds it taken loses its image.
/// Fault to see failing: the lot taken alone at every point of service.
#[test]
fn a_point_of_service_leaves_the_lot_to_the_passes() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
        rig.head(0, &[moved]);
        assert_eq!(settled_during_a_pass(&rig), Some(Some(true)));
        assert!(rig.passes(0).is_some_and(ran));
    });
}

/// The counts come back in the order of the images though the card is late: the last one read is
/// that of the last image. Fault to see failing: the reading put back behind those that follow it.
#[test]
fn the_counts_are_read_in_the_order_of_the_images() {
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
        for turn in 1..=2 {
            // Each of them has something to draw: a still view would count nothing.
            let moved = rig.move_to(0, [0.0, f64::from(turn), -8.0]);
            assert!(rig.image(0, &[moved]).is_some_and(ran));
        }
        rig.serve();
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, u64::MAX);
        rig.card_held = false;
        rig.serve();
        let last = rig.shared().link.images();
        assert_eq!(rig.counts.first().map(|(_, image, _)| *image), Some(last));
    });
}

/// Another size of the output under its capacity compiles nothing: the views read it at each image.
/// Fault to see failing: the size in the declaration of the passes.
#[test]
fn extent_change_under_capacity_recompiles_nothing() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let (compiled, given) = (rig.compiled(0), rig.given);
        for extent in [[32, 48], [64, 16], [64, 48]] {
            rig.resize(0, extent);
            rig.serve();
            assert!(rig.image(0, &[]).is_some_and(ran));
        }
        assert_eq!((rig.compiled(0), rig.given), (compiled, given));
    });
}

/// A pass that records nothing.
struct NoCommand;

impl PassRecord for NoCommand {
    fn record(&self, _: &mut PassContext<'_>, _: Range<u32>) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// A hook of a test: its section, whether its declaration is refused, and the name of its pass.
struct TestHook {
    section: ViewSection,
    refused: bool,
}

impl SectionHook for TestHook {
    fn section(&self) -> ViewSection {
        self.section
    }

    fn declare(
        &self,
        view: &ViewFacts,
        resources: &ViewResources,
        set: &mut PassSetBuilder,
    ) -> Result<(), RenderError> {
        let name = crate::view::passes::of_rank(name_key("test_hook"), view.rank);
        let mut pass = set.pass(name);
        let color = pass
            .copy_to(DeclaredResource::Texture(resources.color))
            .token();
        pass.full_write(color);
        pass.record(Box::new(NoCommand));
        if self.refused {
            return Err(RenderError::CapabilityMissing { what: "a test" });
        }
        Ok(())
    }
}

/// A hook that fails is left out and said; the view is drawn with its own passes and with the hooks
/// that hold. Fault to see failing: the error returned, and no image at all.
#[test]
fn failed_section_hook_keeps_the_view() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let unrun = unrun(&rig.device);
        rig.watch(unrun.views.shade_plain);
        let refused = rig.hooks.add(Box::new(TestHook {
            section: ViewSection::Helpers,
            refused: true,
        }));
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), 1);
        assert_eq!(passes(&rig, 0, "test_probe").len(), 1);
        assert!(passes(&rig, 0, "test_hook").is_empty());
        let said = rig.left_out.first();
        assert!(said.is_some_and(|left| {
            left.view == view && left.hook == refused && left.section == ViewSection::Helpers
        }));
        // Said once: nothing changed since.
        let count = rig.left_out.len();
        rig.serve();
        assert_eq!(rig.left_out.len(), count);
    });
}

/// The plain light is declared while nobody fills the section of the light, and comes back when
/// the hook that did leaves. Fault to see failing: the plain light declared beside the hook.
#[test]
fn plain_light_is_declared_only_without_the_lighting_module() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), 1);
        let hook = rig.hooks.add(Box::new(TestHook {
            section: ViewSection::Lighting,
            refused: false,
        }));
        rig.settle();
        assert!(passes(&rig, 0, PLAIN_LIGHT).is_empty());
        assert_eq!(passes(&rig, 0, "test_hook").len(), 1);
        assert_eq!(rig.hooks.remove(hook), Ok(()));
        rig.settle();
        assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), 1);
    });
}

/// Views opened, resized, closed, objects that come and move: no pipeline is asked once the loading
/// ended. Fault to see failing: a pipeline asked by the first view of a kind.
#[test]
fn render_creates_no_pipeline_after_load() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        rig.device.mark_loading_done();
        let asked = rig.device.pipeline_counts().asked;
        fill(&mut rig, 4);
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        open(&mut rig, 0, ViewKind::Editor);
        let added = rig.add(100, object(100));
        let _ = rig.image(0, &[added]);
        rig.resize(0, [32, 32]);
        rig.settle();
        assert_eq!(rig.board.close(view), Ok(()));
        rig.settle();
        let counts = rig.device.pipeline_counts();
        assert_eq!((counts.asked, counts.after_load), (asked, 0));
    });
}

/// The realization of the reference device `device`.
pub(super) fn reference(device: &GpuDevice) -> &ReferenceDevice {
    device
        .realization()
        .downcast_ref::<ReferenceDevice>()
        .unwrap_or_else(|| panic!("the reference device"))
}

/// The card held, the heads, the images and the points of service all return; the card let go, an
/// image leaves with every step given meanwhile. Fault to see failing: a wait for the card anywhere,
/// the test ends at its limit.
#[test]
fn render_image_never_waits_on_the_gpu() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let before = rig.republished;
        let device = Arc::clone(&rig.device);
        let main = device.queues().native(QueueRole::Main);
        reference(&device).hold_queue(main, true);
        rig.card_held = true;
        for turn in 0..6_u32 {
            let moved = rig.move_to(turn, [0.0, f64::from(turn), -8.0]);
            let _ = rig.image(0, &[moved]);
            rig.serve();
        }
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, u64::MAX);
        rig.card_held = false;
        rig.settle();
        rig.head(0, &[]);
        assert_eq!(carried(&rig), 0, "everything left");
        assert_eq!(rig.republished, before, "nothing was lost");
    });
}

/// Without a view, no output has a pass, a consumer nor a scene, and a point of service allocates
/// nothing; the last view closed gives everything back. Fault to see failing: the scene made with
/// the module.
#[test]
fn render_without_views_costs_one_word_per_image() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        rig.serve();
        assert_eq!(rig.work(0), (false, 0, 0));
        assert_eq!(rig.given, 0);
        let word = allocations_of!(|| {
            assert_eq!(rig.board.with(|table| table.iter().count()), 0);
        });
        assert_eq!(word, 0);
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        assert_eq!(rig.work(0), (true, 1, 1));
        assert_eq!(rig.board.close(view), Ok(()));
        rig.serve();
        assert_eq!(rig.work(0).1, 0, "no consumer any more");
        assert!(!rig.work(0).0, "no pass any more");
    });
}

/// What shows the image of a view is asked to draw again when that image is another texture, once,
/// and never because an image was drawn: the interface has nothing to redo. Fault to see failing:
/// the texture named again at each image.
#[test]
fn view_image_change_requests_a_redraw_without_dirtying_the_ui() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let view = open(&mut rig, 0, ViewKind::Editor);
        let mut bound = BoundView::new(view);
        assert!(!bound.serve(&rig.device, &rig.board), "nothing to show yet");
        rig.settle();
        assert!(bound.serve(&rig.device, &rig.board));
        let Some(first) = rig.board.image(view) else {
            panic!("the view has an image");
        };
        for turn in 1..=3 {
            // A view that has nothing new to show keeps the image it has.
            let moved = rig.move_to(0, [0.0, f64::from(turn), -8.0]);
            assert!(rig.image(0, &[moved]).is_some_and(ran));
            rig.serve();
            assert!(!bound.serve(&rig.device, &rig.board));
        }
        let Some(last) = rig.board.image(view) else {
            panic!("the view keeps its image");
        };
        assert_eq!(last.bind, first.bind);
        assert!(
            last.timeline > first.timeline,
            "a new image, at the same place"
        );
        bound.give_back(&rig.device);
    });
}

/// Once warm, a whole image allocates nothing, whether the steps are read in the upload ring or
/// copied: ten thousand objects move, a thousand enter and as many leave, four views show them. Its
/// heads take the steps and write the views, its passes copy the lot and record; the step that
/// extracts the rows is counted by `extraction_allocates_nothing_once_warm`. Fault to see failing:
/// the commands of a pass gathered in a list made at each image.
#[test]
fn image_allocates_nothing_once_warm() {
    within_limit(|| {
        const MOVED: u32 = 10_000;
        const ADDED: u32 = 1_000;
        const VIEWS: usize = 4;
        // Fixed (test): the images that give every list its room.
        const WARM: u32 = 4;
        const COUNTED: u32 = 3;
        for unified in [true, false] {
            let mut rig = Rig::reference(Rules {
                scene: RenderSceneSettings::default(),
                unified: Some(unified),
                ..Rules::default()
            });
            fill(&mut rig, MOVED + ADDED);
            for kind in [ViewKind::Main, ViewKind::Editor]
                .into_iter()
                .cycle()
                .take(VIEWS)
            {
                open(&mut rig, 0, kind);
            }
            rig.settle();
            for turn in 0..WARM + COUNTED {
                // Two groups past those that move are in the world in turn: it stays as large.
                let (gone, born) = if turn % 2 == 0 {
                    (MOVED, MOVED + ADDED)
                } else {
                    (MOVED + ADDED, MOVED)
                };
                let mut step = Step::default();
                for index in 0..ADDED {
                    let mut left = rig.remove(gone + index);
                    let mut added = rig.add(born + index, object(born + index));
                    if step.head.is_empty() {
                        step.head.append(&mut left.head);
                    } else {
                        step.head.extend(left.head.pop());
                    }
                    step.placements.append(&mut left.placements);
                    step.rows.append(&mut added.rows);
                    step.added.append(&mut added.added);
                }
                for index in 0..MOVED {
                    let place = [f64::from(index), f64::from(turn), -8.0];
                    step.placements
                        .append(&mut rig.move_to(index, place).placements);
                }
                let (left, made) = rig.image_by_hand(0, core::slice::from_ref(&step));
                if turn >= WARM {
                    assert!(left, "unified {unified}, turn {turn}: recorded whole");
                    // A record of each that moves, of each that left and of each that entered.
                    assert_eq!(carried(&rig), MOVED + 2 * ADDED);
                    assert_eq!(made, 0, "unified {unified}, turn {turn}");
                }
                // The card plays an image that carries the same records.
                rig.settle();
            }
            assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), VIEWS);
            assert_eq!(passes(&rig, 0, UPLOAD).len(), 1);
        }
    });
}

/// One object that moves among a hundred thousand sends one record of 64 bytes, and nothing else of
/// the scene, whether the ring is read by the card or copied from. Fault to see failing: the block
/// of the object sent again with its record; the count emptied as the next image begins.
#[test]
fn one_moved_instance_among_100k_sends_one_record() {
    within_limit(|| {
        const OBJECTS: u32 = 100_000;
        const MOVED: u32 = 54_321;
        for unified in [true, false] {
            let mut rig = Rig::reference(Rules {
                scene: RenderSceneSettings::default(),
                unified: Some(unified),
                ..Rules::default()
            });
            fill(&mut rig, OBJECTS);
            open(&mut rig, 0, ViewKind::Main);
            rig.settle();
            let moved = rig.move_to(MOVED, [0.0, 3.0, -8.0]);
            rig.head(0, &[moved]);
            assert_eq!(carried(&rig), 1);
            assert!(rig.passes(0).is_some_and(ran));
            let sent =
                |rig: &Rig| rig.with_scene(|scene| rig.shared().link.sent(scene.last_image_left()));
            assert_eq!(sent(&rig), 64, "unified {unified}");
            // The next image begins: what it sends is not known yet, the last count stays.
            rig.head(0, &[]);
            assert_eq!(sent(&rig), 64, "unified {unified}, an image under way");
        }
    });
}

/// An output without a window has its passes before its stage, for the graph of that stage is made
/// of them: the stage added, they stay. Fault to see failing: the output taken for another one, its
/// passes given again.
#[test]
fn a_stage_added_after_the_passes_keeps_them() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let given = rig.given;
        assert!(!rig.add_stage_late(0));
        rig.serve();
        assert_eq!((rig.work(0), rig.given), ((true, 1, 1), given));
        assert!(rig.image(0, &[]).is_some_and(ran));
    });
}

/// The room of the visible list is the setting when there is one, that of the scene otherwise, and
/// each of them is declared to the graph. Fault to see failing: the setting read at the birth of
/// the scene only.
#[test]
fn the_visible_capacity_follows_its_setting() {
    within_limit(|| {
        const ASKED: u32 = 2_048;
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let (ruled, given) = (rig.view_room().1, rig.given);
        assert_ne!(ruled, ASKED);
        rig.rules.visible_meshlets = Some(ASKED);
        rig.settle();
        assert_eq!((rig.view_room().1, rig.given), (ASKED, given + 1));
        rig.rules.visible_meshlets = None;
        rig.settle();
        assert_eq!((rig.view_room().1, rig.given), (ruled, given + 2));
    });
}

/// Where a test puts a camera, `x` metres from the origin.
fn at(x: f64) -> CameraPlace {
    CameraPlace::new(WorldPosition::from_array([x, 1.0, 4.0]), Quat::IDENTITY)
}

/// A pane of `extent` pixels on the first output.
fn pane(rig: &Rig, extent: [u32; EXTENT_AXES]) -> Pane {
    Pane {
        output: rig.graph_of(0),
        extent,
        projection: Projection::default(),
    }
}

/// The view of a pane opens with it, follows its size without new passes, waits for an output too
/// small, and leaves with it. Fault to see failing: the view closed and opened again at each size.
#[test]
fn a_view_lives_and_resizes_with_its_pane() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        rig.serve();
        let views = rig.views();
        let mut shown = PaneView::new(name_key("pane"));
        let full = pane(&rig, [64, 48]);
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        let Some(view) = shown.view() else {
            panic!("the pane shown has its view");
        };
        assert_eq!(shown.image(&views), None, "no image yet");
        rig.settle();
        assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), 1);
        let given = rig.given;

        let half = pane(&rig, [40, 20]);
        assert_eq!(shown.follow(&views, Some(&half), at(0.0)), Ok(()));
        rig.serve();
        assert!(rig.image(0, &[]).is_some_and(ran));
        assert_eq!(views.drawn_extent(view), Some([40, 20]));
        assert_eq!(
            (shown.view(), rig.given),
            (Some(view), given),
            "nothing compiled"
        );

        let larger = pane(&rig, [65, 48]);
        assert_eq!(
            shown.follow(&views, Some(&larger), at(0.0)),
            Err(RenderError::ViewOverCapacity)
        );
        assert_eq!(views.drawn_extent(view), Some([40, 20]), "as it was");

        assert_eq!(shown.follow(&views, None, at(0.0)), Ok(()));
        assert_eq!((shown.view(), views.is_open(view)), (None, false));
        rig.serve();
        assert!(!rig.work(0).0, "no pass any more");

        let empty = pane(&rig, [0, 48]);
        assert_eq!(shown.follow(&views, Some(&empty), at(0.0)), Ok(()));
        assert_eq!(shown.view(), None, "a pane without a pixel is hidden");
    });
}

/// A view closed by another than its pane is opened again while the pane is shown. Fault to see
/// failing: a camera moved for ever in a view that is gone.
#[test]
fn a_pane_shown_opens_its_view_again() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        rig.serve();
        let views = rig.views();
        let mut shown = PaneView::new(name_key("pane"));
        let full = pane(&rig, [64, 48]);
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        let Some(first) = shown.view() else {
            panic!("the pane shown has its view");
        };
        assert_eq!(views.close_view(first), Ok(()));
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        let again = shown.view();
        assert!(again.is_some_and(|view| view != first && views.is_open(view)));
    });
}

/// The camera of a pane moves at each image: neither who moves it nor the images allocate, and
/// nothing is asked of the render. Fault to see failing: the camera sent by `set_view`, which locks
/// the table and asks a point of service.
#[test]
fn a_camera_in_the_hand_allocates_nothing() {
    within_limit(|| {
        // Fixed (test): the images that give every list its room.
        const WARM: u32 = 4;
        const COUNTED: u32 = 4;
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 16);
        rig.serve();
        let views = rig.views();
        let mut shown = PaneView::new(name_key("pane"));
        let full = pane(&rig, [64, 48]);
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        rig.settle();
        let version = rig.board.with(|table| table.version());
        for turn in 0..WARM + COUNTED {
            let place = at(f64::from(turn) + 1.0);
            let mut followed = Ok(());
            let moved = allocations_of!(|| {
                followed = shown.follow(&views, Some(&full), place);
            });
            assert_eq!(followed, Ok(()));
            assert_eq!(moved, 0, "turn {turn}");
            let (left, made) = rig.image_by_hand(0, &[]);
            assert!(left, "turn {turn}: recorded whole");
            if turn >= WARM {
                assert_eq!(made, 0, "turn {turn}");
            }
            rig.settle();
        }
        assert_eq!(rig.board.with(|table| table.version()), version);
    });
}

/// In a window whose interface is painted by the processor, the passes of the interface come with
/// those of the view, and stay alone once it is closed. Fault to see failing: the passes of the
/// interface taken away with the view, and the window never filled again.
#[test]
fn a_painted_window_keeps_its_interface_without_a_view() {
    /// Fixed (test): the pass of the interface.
    const INTERFACE: &str = "present_painted";
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        let Some(_painter) = PaintedLayer::open(&rig.window_of(0), Box::new(|| {})) else {
            panic!("the only painter");
        };
        rig.serve();
        let views = rig.views();
        let mut shown = PaneView::new(name_key("pane"));
        let full = pane(&rig, [64, 48]);
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        rig.settle();
        let counts = |rig: &Rig| [PLAIN_LIGHT, INTERFACE].map(|pass| passes(rig, 0, pass).len());
        assert_eq!(counts(&rig), [1, 1]);
        assert_eq!(shown.follow(&views, None, at(0.0)), Ok(()));
        // Fixed (test): the change given, compiled, then taken.
        for _ in 0..3 {
            rig.serve();
        }
        assert_eq!(counts(&rig), [0, 1]);
    });
}
