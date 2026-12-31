//! The images on the reference device: what the processor decides, records and sends. What a shader
//! writes is tested by `sealed_tests`.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, Ordering};
use std::collections::BTreeMap;
use std::sync::Arc;

use t3dd_base::NanoDuration;
use t3dd_base::test_support::{
    TEST_PAUSE, TEST_WAIT_LIMIT, allocations_of, name_key, until_within, within_limit,
};
use t3dd_frame::publish::{TransformRecord, flags};
use t3dd_gpu::reference::ReferenceDevice;
use t3dd_gpu::{
    EXTENT_AXES, GpuDevice, GpuMemorySettings, PassHeader, PassRegion, QueueRole, RegionOutcome,
    RingGrowth,
};
use t3dd_math::{Quat, WorldPosition};
use t3dd_present::PaintedLayer;
use t3dd_render_graph::{
    CurrentTextures, DeclaredBufferDesc, DeclaredResource, ImageFacts, ImageLoss, PassContext,
    PassDecision, PassRecord, PassSetBuilder, RecordFault, Use,
};

use super::output::BoundView;
use super::rig::{Object, Rig, Rules, Step, lost_images, unrun};
use super::switch_tests::submitted;
use crate::component::{MeshShape, MeshSource, RenderedMesh};
use crate::error::RenderError;
use crate::scene::card::{Left, bytes_of};
use crate::scene::intake::{SceneRules, SharedScene, ran};
use crate::scene::lent::Lent;
use crate::scene::lot::ImageLot;
use crate::scene::model::SceneCounts;
use crate::scene::table::Place;
use crate::settings::RenderSceneSettings;
use crate::shaders::generated::{InstanceRecord, PlacementMove};
use crate::view::camera::{CameraPlace, Projection};
use crate::view::contribution::LeftOut;
use crate::view::desc::{ViewChange, ViewKind, ViewOutputId, ViewRules};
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
        let settled = rig.brought(0).0;
        assert!(settled >= 8, "each instance came");
        let added = rig.add(8, object(8));
        rig.head(0, &[added]);
        assert_eq!(rig.brought(0).0, settled, "no pass has run");
        assert!(rig.passes(0).is_some_and(ran));
        assert_eq!(rig.brought(0).0, settled + 1);
        rig.head(0, &[]);
        let _ = rig.passes(0);
        assert_eq!(rig.brought(0).0, settled + 1);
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
        for _ in 0..=lost_images() {
            rig.head(0, &[crowd(800)]);
            let lost = rig.passes(0).and_then(|end| end.lost);
            assert!(
                matches!(lost, Some(ImageLoss::Retaken | ImageLoss::PathBlocked)),
                "{lost:?}"
            );
            assert!(!rig.gives_up(0), "the passes that follow are on their way");
        }
        // Once the scene knows how short their buffer is, the ones on trial draw on.
        rig.head(0, &[]);
        assert!(rig.passes(0).is_some_and(ran));
        rig.compilations_held = false;
        rig.settle();
        assert!(rig.compiled(0) > compiled + 1);
    });
}

/// The point of service holds the lot while the passes of several images in a row read it: each image
/// is lost, none counts against the graph, and the next one shows the object where it went. Fault seen
/// failing: the loss blamed by the passes of the scene, and the graph given up.
#[test]
fn a_lot_held_during_the_passes_gives_no_form_up() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let (given, compiled) = (rig.given, rig.compiled(0));
        let moved = rig.move_to(5, [0.0, 3.0, -8.0]);
        rig.head(0, &[moved]);
        for _ in 0..=lost_images() {
            let shared = Arc::clone(rig.shared());
            let end = shared.link.lots.change(|_| rig.passes(0));
            let end = end.unwrap_or_else(|| panic!("nobody reads the lot between two images"));
            assert_eq!(end.and_then(|end| end.lost), Some(ImageLoss::Retaken));
            assert!(!rig.gives_up(0), "the next image finds the lot");
            rig.head(0, &[]);
        }
        assert!(rig.passes(0).is_some_and(ran));
        rig.settle();
        assert_eq!((rig.given, rig.compiled(0)), (given, compiled), "one form");
    });
}

/// The point of service takes the lot once the passes of the scene, off, no longer ask for it: the
/// light finds it gone, or the reading of the counts when another module lights the view. Neither
/// counts against the graph. Faults seen failing: the loss blamed by the light; blamed by the reading.
#[test]
fn a_lot_taken_after_the_scene_gives_no_form_up() {
    for (section, lights) in [(ViewSection::Helpers, 1), (ViewSection::Lighting, 0)] {
        within_limit(move || {
            let mut rig = Rig::reference(Rules::default());
            fill(&mut rig, 8);
            open(&mut rig, 0, ViewKind::Main);
            rig.settle();
            let taker = Arc::new(LotTaker {
                shared: Arc::clone(rig.shared()),
                armed: AtomicBool::new(false),
                taken: Lent::new(Vec::new()),
            });
            let _ = rig.hooks.add(Box::new(TestHook {
                section,
                fault: HookFault::None,
                taker: Some(Arc::clone(&taker)),
            }));
            rig.settle();
            assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), lights);
            rig.head(0, &[]);
            taker.armed.store(true, Ordering::Relaxed);
            let end = rig.passes(0);
            taker.armed.store(false, Ordering::Relaxed);
            let taken = taker.taken.with(core::mem::take).unwrap_or_default();
            assert!(!taken.is_empty(), "the lot was gone");
            let scene = submitted(&rig, 0, "render_scene_");
            assert_eq!(scene, 0, "the scene asked before");
            taker.shared.link.lots.put_back(taken);
            // An image retaken is lost alone: a fault of a pass is what the graph counts.
            assert_eq!(end.and_then(|end| end.lost), Some(ImageLoss::Retaken));
            assert!(rig.image(0, &[]).is_some_and(ran));
        });
    }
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
/// placements, and the ring does not grow, held by a load in the background. What the scene sends
/// leaves by parts: no image is lost, no form given up, and the world is there whole before the ring
/// grew; once it may, it does by itself. Fault seen failing: the moves sent in one piece,
/// `gpu.upload_full` at each image, then the form given up and nothing left to draw (request 381, request 385).
#[test]
fn a_heavy_load_leaves_by_parts_while_the_ring_is_in_use() {
    heavy_load(true, false);
}

/// The same with the records of the steps in a buffer of the card.
#[test]
fn a_heavy_load_leaves_by_parts_through_a_buffer_while_the_ring_is_in_use() {
    heavy_load(false, false);
}

/// The same, the ring held by the budget of the memory, nearly full. Once the world is there, nothing
/// is asked any more, however long the memory stays full. Fault seen failing: as above (request 385).
#[test]
fn a_heavy_load_leaves_by_parts_while_the_memory_is_full() {
    heavy_load(true, true);
}

/// The same with the records of the steps in a buffer of the card.
#[test]
fn a_heavy_load_leaves_by_parts_through_a_buffer_while_the_memory_is_full() {
    heavy_load(false, true);
}

/// The heavy load above, the records of a step read in the ring itself when the memory is `unified`,
/// else through a buffer of the room the form declared; the memory `full`, or the ring in use.
fn heavy_load(unified: bool, full: bool) {
    within_limit(move || {
        const REGION: u64 = 1 << 20;
        const OBJECTS: u32 = 140_000;
        // Far more than the parts of the load.
        const IMAGES: u32 = 400;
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
        let held = (!full).then(|| {
            device
                .begin_background_region()
                .unwrap_or_else(|error| panic!("a background region: {error}"))
        });
        if full {
            fill_memory(&device);
        }
        fill(&mut rig, OBJECTS);
        let mut steps = vec![rig.whole()];
        let mut came = false;
        for _ in 0..IMAGES {
            let lost = rig.image(0, &steps).and_then(|end| end.lost);
            assert!(
                !matches!(
                    lost,
                    Some(ImageLoss::NoReserve | ImageLoss::PassFault | ImageLoss::CommandFault)
                ),
                "unified {unified}, full {full}: {lost:?}"
            );
            let asked = rig.republished;
            rig.serve();
            // The scene asks the world whole once it has the room for it.
            let again = (rig.republished != asked).then(|| rig.whole());
            steps = again.into_iter().collect();
            came = steps.is_empty() && rig.is_whole();
            if came {
                break;
            }
        }
        assert!(came, "the world is there: {:?}", rig.scene_counts());
        assert_eq!(ring.switched(), switched, "the ring did not grow");
        if full {
            assert_eq!(ring.growth().0, RingGrowth::HeldByBudget);
            // The memory stays full: nothing is asked for it, neither a turn nor an image nor the ring.
            rig.serve();
            let tried = ring.growth_held();
            for _ in 0..MOST_TURNS {
                rig.serve();
                assert!(!rig.comes_back && !rig.wants_image);
            }
            assert_eq!(ring.growth_held(), tried);
        }
        // The memory is free again: nobody asks anything more, and the ring grows.
        drop(held);
        device.set_memory_settings(&GpuMemorySettings::default());
        rig.settle();
        assert!(ring.region_bytes() > region);
    });
}

/// Leaves the upload ring of `device` no memory to grow.
fn fill_memory(device: &GpuDevice) {
    device.set_memory_settings(&GpuMemorySettings {
        warning_permille: 0,
        critical_permille: 0,
        ..GpuMemorySettings::default()
    });
}

/// The placements the card has, as the passes of the images that left wrote them: by place, the
/// last record applied there, `None` for no placement.
#[derive(Clone, Debug, Default)]
struct CardPlacements(BTreeMap<u32, Option<TransformRecord>>);

impl CardPlacements {
    /// Those once the image under way has left: the moves of its lot, then the records it applies, each
    /// where the table of the entities says.
    fn after(&self, rig: &Rig) -> Self {
        let mut next = self.clone();
        let read = rig.shared().link.lots.read(|lot| {
            let units = lot.window_units().iter().map(|unit| lot.in_window(unit));
            let records: Vec<_> = units
                .flat_map(|unit| lot.records_of(&unit).concat())
                .collect();
            (lot.moves.clone(), records)
        });
        let Some((moves, records)) = read else {
            panic!("nobody holds the lot");
        };
        for moved in moves {
            let from = self.0.get(&moved.from).copied().flatten();
            next.0.insert(moved.to, from);
        }
        rig.with_scene(|scene| {
            for record in records {
                let place = scene.model.place(record.instance);
                if place != Place::None {
                    let gone = record.flags & flags::VANISHED != 0;
                    next.0.insert(place.word(), (!gone).then_some(record));
                }
            }
        });
        next
    }

    /// The placement of the entity `index`, none for one not placed.
    fn of(&self, rig: &Rig, index: u32) -> Option<TransformRecord> {
        let place = rig.with_scene(|scene| scene.model.place(index).word());
        self.0.get(&place).copied().flatten()
    }
}

/// A region of the upload ring that stays small, a scene that sends a small part of it, and the
/// memory full: a load of some hundreds of objects takes several images.
fn narrow_rig(objects: u32) -> Rig {
    narrow_rig_with(objects, |_| {})
}

/// The same, its rules changed by `change`.
fn narrow_rig_with(objects: u32, change: impl FnOnce(&mut Rules)) -> Rig {
    let mut rules = Rules {
        scene: RenderSceneSettings {
            upload_share_permille: 50,
            ..RenderSceneSettings::default()
        },
        upload_region_bytes: Some(1 << 20),
        ..Rules::default()
    };
    change(&mut rules);
    let mut rig = Rig::reference(rules);
    fill(&mut rig, objects);
    open(&mut rig, 0, ViewKind::Main);
    rig.settle();
    fill_memory(&rig.device);
    rig
}

/// Objects come at each image, so many that some always wait to enter, and one object moves all
/// along: its steps reach the card all the same, each a few images after it came. Fault seen failing:
/// the steps kept until no object waits to enter, which never comes, and the object still for ever
/// (request 385).
#[test]
fn what_moves_goes_on_while_a_load_never_ends() {
    within_limit(|| {
        const KEPT: u32 = 8;
        /// Almost what an image admits: those that come while the arrays grow are never caught up.
        const COMES: u32 = 300;
        const IMAGES: u32 = 48;
        /// The most images during which the object stays still, those the arrays that grow take.
        const STILL: u32 = 16;
        let mut rig = narrow_rig(KEPT);
        let mut card = CardPlacements::default();
        let (mut still, mut longest, mut next) = (0, 0, KEPT);
        let mut held = 0;
        for image in 0..IMAGES {
            let mut step = rig.move_to(1, [0.0, f64::from(image) + 1.0, -8.0]);
            for index in next..next + COMES {
                let mut came = rig.add(index, object(index));
                step.rows.append(&mut came.rows);
                step.added.append(&mut came.added);
            }
            next += COMES;
            let asked = rig.republished;
            rig.serve();
            if rig.republished != asked {
                step = rig.whole();
            }
            let before = card.of(&rig, 1);
            rig.head(0, &[step]);
            let after = card.after(&rig);
            held += u32::from(rig.with_scene(|scene| scene.model.held_back()) > 0);
            if rig.passes(0).is_some_and(ran) {
                card = after;
            }
            if card.of(&rig, 1) == before {
                still += 1;
                longest = longest.max(still);
            } else {
                still = 0;
            }
        }
        assert!(held > IMAGES / 2, "{held} images left objects waiting");
        assert!(longest <= STILL, "still for {longest} images");
    });
}

/// `render.scene.upload_share_permille` holds from the next image on. Fault to see failing: the share
/// of the opening kept.
#[test]
fn the_share_of_the_ring_a_scene_takes_follows_its_setting() {
    within_limit(|| {
        const OBJECTS: u32 = 4_000;
        let mut rig = narrow_rig(OBJECTS);
        let all = rig.whole().placements;
        let applied = |rig: &mut Rig, share: u32| {
            let rules = SceneRules::of(&RenderSceneSettings {
                upload_share_permille: share,
                ..rig.rules.scene
            });
            let _ = rig.shared().scene.with(|scene| scene.set_rules(&rules));
            rig.settle();
            let step = Step {
                placements: all.clone(),
                ..Step::default()
            };
            rig.head(0, &[step]);
            let window = rig.shared().link.lots.read(|lot| lot.window().len());
            let _ = rig.passes(0);
            window.unwrap_or_else(|| panic!("nobody holds the lot"))
        };
        let (narrow, wide) = (applied(&mut rig, 50), applied(&mut rig, 150));
        assert!(narrow > 0 && wide >= narrow * 2, "{narrow} then {wide}");
    });
}

/// A step that moves the `count` objects after the `*next` first ones, one place further than `*next`
/// says, among `objects` taken in turn.
fn moved_in_turn(rig: &mut Rig, next: &mut u32, count: u32, objects: u32) -> Step {
    let mut step = Step::default();
    for index in *next..*next + count {
        let turn = f64::from(index / objects);
        let mut one = rig.move_to(index % objects, [f64::from(index % objects), turn, -8.0]);
        step.placements.append(&mut one.placements);
    }
    *next += count;
    step
}

/// Others take the room of the image to come in the upload ring, but for `left` bytes.
fn crowd_the_ring(device: &GpuDevice, left: u64) {
    for region in 0..device.upload_ring().regions() {
        let taken = device.upload_room(region).saturating_sub(left);
        let bytes = usize::try_from(taken).unwrap_or_else(|error| panic!("bytes: {error}"));
        let mut pass = device
            .begin_copy(&PassHeader::main(1, PassRegion::image(region)))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let _ = pass
            .upload(bytes, &mut |_| {})
            .unwrap_or_else(|error| panic!("the room of others: {error}"));
        let _ = pass
            .finish()
            .unwrap_or_else(|error| panic!("the tape of others: {error}"));
    }
}

/// As many objects move at each image as an image applies, over a remainder that never leaves, for
/// longer than the lot of the scene holds: no record is lost, and the world is not asked whole again.
/// Then more come at once than the lot holds: the repair does not wait for the remainder. Faults seen
/// failing: the room of the records the card has given back once the lot is empty alone, and the repair
/// kept until then (request 385).
#[test]
fn a_remainder_that_never_leaves_loses_no_record() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        const IMAGES: u32 = 40;
        let mut rig = narrow_rig(OBJECTS);
        let mut next = 0;
        let asked = rig.republished;
        let window = |rig: &Rig| {
            let window = rig.shared().link.lots.read(|lot| lot.window().len());
            t3dd_base::saturated_u32(window.unwrap_or_else(|| panic!("nobody holds the lot")))
        };
        let left = |rig: &Rig| rig.shared().link.lots.read(ImageLot::records_left);
        let first = moved_in_turn(&mut rig, &mut next, OBJECTS, OBJECTS);
        let _ = rig.image(0, &[first]);
        let mut applied = 0;
        for _ in 0..IMAGES {
            // As many as the image before applied: read before the point of service settles it.
            let count = window(&rig);
            rig.serve();
            let step = moved_in_turn(&mut rig, &mut next, count, OBJECTS);
            rig.head(0, &[step]);
            assert!(left(&rig) > Some(window(&rig)), "a remainder waits");
            assert_eq!(rig.with_scene(|scene| scene.room.lost), 0);
            applied += window(&rig);
            assert!(rig.passes(0).is_some_and(ran));
        }
        let room = rig.with_scene(|scene| scene.room.records());
        assert!(applied > room + room, "{applied} records through {room}");
        assert_eq!(rig.republished, asked, "nothing to repair");

        let count = window(&rig);
        let burst = moved_in_turn(&mut rig, &mut next, room, OBJECTS);
        let mut steps = vec![burst];
        for _ in 0..IMAGES {
            steps.push(moved_in_turn(&mut rig, &mut next, count, OBJECTS));
            rig.head(0, &core::mem::take(&mut steps));
            assert!(left(&rig) > Some(window(&rig)), "a remainder waits");
            let _ = rig.passes(0);
            rig.serve();
            if rig.republished != asked {
                break;
            }
        }
        assert!(
            rig.with_scene(|scene| scene.room.lost) > 0,
            "too much at once"
        );
        assert_eq!(rig.republished, asked + 1, "repaired under the load");
    });
}

/// Others fill the upload ring while the records of an image are sent, but for its first unit: the
/// image is given up, the one before stays, whichever pass sends them. What an image sends then comes
/// back though the load does not end. Faults seen failing: the image left with its first unit alone,
/// where an index taken again shows the place of its former owner; and half as much sent until the load
/// ends (request 385).
#[test]
fn an_image_leaves_with_all_its_records_or_not_at_all() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        const UNIT: u32 = 256;
        /// What the views of the image may send beside.
        const VIEWS: u64 = 2_048;
        const IMAGES: u32 = 12;
        for unified in [false, true] {
            let mut rig = narrow_rig_with(OBJECTS, |rules| {
                rules.unified = Some(unified);
                rules.scene.upload_unit_slots = UNIT;
            });
            let mut next = 0;
            let window = |rig: &Rig| {
                let read = |lot: &ImageLot| (lot.window().len(), lot.window_units().len());
                let window = rig.shared().link.lots.read(read);
                window.unwrap_or_else(|| panic!("nobody holds the lot"))
            };
            let first = moved_in_turn(&mut rig, &mut next, OBJECTS, OBJECTS);
            let _ = rig.image(0, &[first]);
            let mut image = |rig: &mut Rig, crowded: bool| {
                let (count, _) = window(rig);
                rig.serve();
                let step = moved_in_turn(rig, &mut next, t3dd_base::saturated_u32(count), OBJECTS);
                rig.head(0, &[step]);
                if crowded {
                    let unit = u64::from(UNIT) * bytes_of::<TransformRecord>();
                    crowd_the_ring(&rig.device, unit + VIEWS);
                }
                let sent = window(rig);
                (sent, rig.passes(0).is_some_and(ran))
            };
            let ((whole, units), left) = image(&mut rig, false);
            assert!(left && units > 1, "{units} units");
            let (_, left) = image(&mut rig, true);
            assert!(
                !left,
                "unified {unified}: an image left without all its records"
            );
            // The others keep the room they took until an image leaves.
            let mut sizes = Vec::new();
            for _ in 0..IMAGES {
                let ((records, _), left) = image(&mut rig, false);
                if left {
                    sizes.push(records);
                }
            }
            assert!(sizes.first() < Some(&whole), "{sizes:?} after {whole}");
            assert_eq!(sizes.last(), Some(&whole), "{sizes:?} after {whole}");
            let left = rig.shared().link.lots.read(ImageLot::records_left);
            assert!(left > Some(0), "the load goes on");
        }
    });
}

/// Others hold the upload ring, which grows no more, but for the least a scene sends: image after image
/// is refused, more than a form may lose, and the output draws on once the scene sends little enough. Fault
/// seen failing: the refusals counted against the form, and the output stopped (request 385).
#[test]
fn a_ring_others_hold_stops_no_output() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        /// The least a scene sends, and what the views of the image may send beside.
        const LEFT: u64 = 8_192;
        const IMAGES: u32 = 12;
        for unified in [false, true] {
            let mut rig = narrow_rig_with(OBJECTS, |rules| {
                rules.unified = Some(unified);
                rules.scene.upload_share_permille = 500;
            });
            let mut next = 0;
            let mut refused = 0;
            let mut left = false;
            for _ in 0..IMAGES {
                serve_with_a_free_ring(&mut rig);
                let step = moved_in_turn(&mut rig, &mut next, OBJECTS, OBJECTS);
                rig.head(0, &[step]);
                crowd_the_ring(&rig.device, LEFT);
                let end = rig.passes(0);
                assert!(!rig.gives_up(0), "unified {unified}: {refused} refused");
                left = end.is_some_and(ran);
                if left {
                    break;
                }
                assert_eq!(end.and_then(|end| end.lost), Some(ImageLoss::NoReserve));
                refused += 1;
            }
            assert!(refused > lost_images(), "{refused} refused");
            let growth = rig.device.upload_ring().growth().0;
            assert_eq!(growth, RingGrowth::HeldByBudget);
            assert!(left, "the scene sends little enough");
        }
    });
}

/// The point of service between two images, the regions of the upload ring free: it looks for a larger one,
/// in vain when the memory is full.
fn serve_with_a_free_ring(rig: &mut Rig) {
    let regions = 0..rig.device.upload_ring().regions();
    regions
        .clone()
        .for_each(|region| rig.device.abandon_upload_region(region));
    rig.serve();
    for region in regions {
        let opened = rig.device.begin_upload_region(region);
        assert_eq!(opened, Ok(RegionOutcome::Opened));
    }
}

/// Others hold the upload ring, down to the least a scene sends, while a new form is on trial: the scene
/// sends less at each image, the form in its place meanwhile; at its least, the form is given up. The one
/// before draws, and the new one comes back by itself once there is room. Faults to see failing: the form
/// on trial excused for ever, the window still; given up before the scene sends its least; never tried
/// again.
#[test]
fn a_form_on_trial_goes_back_once_the_scene_sends_its_least_then_comes_again() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        /// Less than the least a scene sends and what the views of the image send beside.
        const LEFT: u64 = 4_096;
        const IMAGES: u32 = 40;
        let mut rig = narrow_rig_with(OBJECTS, |rules| {
            rules.unified = Some(false);
            rules.scene.upload_share_permille = 500;
        });
        assert!(!rig.is_on_trial(0));
        rig.ask_another_form();
        let mut next = 0;
        let step = moved_in_turn(&mut rig, &mut next, OBJECTS, OBJECTS);
        let mut steps = vec![step];
        let mut lost = Vec::new();
        while !rig.gives_up(0) {
            assert!(lost.len() < IMAGES as usize, "never given up: {lost:?}");
            serve_with_a_free_ring(&mut rig);
            assert!(rig.is_on_trial(0));
            rig.head(0, &steps);
            steps.clear();
            crowd_the_ring(&rig.device, LEFT);
            lost.push(rig.passes(0).and_then(|end| end.lost));
        }
        let blamed = lost
            .iter()
            .filter(|lost| **lost == Some(ImageLoss::PassFault));
        assert_eq!(blamed.count(), lost_images() as usize, "{lost:?}");
        assert!(
            lost.len() > 2 * lost_images() as usize,
            "the scene sent less first: {lost:?}"
        );
        let compiled = rig.compiled(0);
        rig.go_back(0);
        assert!(!rig.is_on_trial(0), "the form before");
        serve_with_a_free_ring(&mut rig);
        assert_eq!(rig.compiled(0), compiled, "no image had room yet");
        assert!(rig.image(0, &[]).is_some_and(ran), "it draws");
        let came = (0..IMAGES).any(|_| {
            rig.serve();
            let left = rig.image(0, &[]).is_some_and(ran);
            left && rig.compiled(0) > compiled && !rig.is_on_trial(0)
        });
        assert!(came, "the new form draws once there is room");
    });
}

/// More comes at once than the lot holds, and the card refuses any growth: once what came before the loss
/// has left, the whole world is asked again, which the lot holds. It comes: nothing is left to repair.
/// Faults seen failing: the repair kept until the growth, which never comes; the losses kept after the
/// world came whole (request 385).
#[test]
fn a_loss_is_repaired_though_the_card_refuses_to_grow() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        const IMAGES: u32 = 200;
        let mut rig = narrow_rig(OBJECTS);
        let room = rig.with_scene(|scene| scene.room.records());
        // The point of service of the records alone, the card giving nothing.
        let repair = |rig: &Rig| {
            let served = rig.shared().scene.with(|scene| {
                let slots = scene.model.capacity();
                scene.room.serve(slots, 0, &mut |_| false)
            });
            served.unwrap_or_else(|| panic!("nobody holds the scene"))
        };
        let mut next = 0;
        let burst = moved_in_turn(&mut rig, &mut next, room + OBJECTS, OBJECTS);
        for whole in [true, false] {
            rig.head(0, core::slice::from_ref(&burst));
            assert!(rig.with_scene(|scene| scene.room.lost) > 0, "too much");
            assert!(!repair(&rig).republish, "what came before leaves first");
            if whole {
                let world = rig.whole();
                rig.head(0, &[world]);
            }
            let asked = (0..IMAGES).any(|_| {
                let _ = rig.passes(0);
                rig.head(0, &[]);
                repair(&rig).republish
            });
            assert_eq!(asked, !whole, "the world came whole: {whole}");
            assert_eq!(rig.with_scene(|scene| scene.room.records()), room);
        }
    });
}

/// A world whose complete publication places more entities than the lot holds, cameras and lights
/// beside its objects, on a card that refuses any growth: the first repair learns it, and the world is
/// not asked again in the same room. Once the card gives more, it is. Fault to see failing: the objects
/// drawn alone counted, the world asked whole again and again.
#[test]
fn a_world_too_large_for_the_card_is_not_asked_again_without_end() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        const IMAGES: u32 = 200;
        let mut rig = narrow_rig(OBJECTS);
        let room = rig.with_scene(|scene| scene.room.records());
        assert!(room >= OBJECTS, "the objects alone fit: {room}");
        rig.unseen = room - OBJECTS + 1;
        let repair = |rig: &Rig, grants: bool| {
            let served = rig.shared().scene.with(|scene| {
                let slots = scene.model.capacity();
                scene.room.serve(slots, 0, &mut |_| grants)
            });
            served.unwrap_or_else(|| panic!("nobody holds the scene"))
        };
        let mut next = 0;
        let burst = moved_in_turn(&mut rig, &mut next, room + OBJECTS, OBJECTS);
        rig.head(0, &[burst]);
        let mut asked = 0;
        for _ in 0..IMAGES {
            let _ = rig.passes(0);
            if repair(&rig, false).republish {
                asked += 1;
                let world = rig.whole();
                rig.head(0, &[world]);
                let lost = rig.shared().link.lots.read(|lot| lot.plan.lost());
                assert_eq!(lost.map(|lost| lost > 0), Some(true), "it does not fit");
            } else {
                rig.head(0, &[]);
            }
        }
        assert_eq!(asked, 1, "asked once, to learn what it holds");
        let repaired = repair(&rig, true);
        assert!(repaired.grown.is_some_and(|records| records > room));
        assert!(repaired.republish, "it fits once the card gives more");
    });
}

/// Many objects move, then half of them leave and others take their indices, while the steps leave by
/// parts: no image shows one where the former owner of its index was. Fault seen failing: the new ones
/// admitted before the last steps of the former ones were applied, drawn at their places (request 385).
#[test]
fn an_index_taken_again_never_shows_the_place_of_the_former_one() {
    within_limit(|| {
        const OBJECTS: u32 = 2_000;
        const IMAGES: u32 = 200;
        const BORN: f64 = 7.0;
        let mut rig = narrow_rig(OBJECTS);
        let mut card = CardPlacements::default();
        let mut moved = Step::default();
        for index in 0..OBJECTS {
            let mut one = rig.move_to(index, [f64::from(index), 3.0, -8.0]);
            moved.placements.append(&mut one.placements);
        }
        let mut born = Step::default();
        for index in OBJECTS / 2..OBJECTS {
            let mut gone = rig.remove(index);
            born.head.append(&mut gone.head);
            born.placements.append(&mut gone.placements);
            let mut object = Object::new(RenderedMesh::default(), [f64::from(index), BORN, -8.0]);
            object.generation = 2;
            let mut came = rig.add(index, object);
            born.rows.append(&mut came.rows);
            born.added.append(&mut came.added);
        }
        let mut steps = vec![moved, born];
        let mut parts = 0;
        for _ in 0..IMAGES {
            rig.head(0, &core::mem::take(&mut steps));
            let after = card.after(&rig);
            for index in OBJECTS / 2..OBJECTS {
                let shown = rig.with_scene(|scene| match scene.model.place(index) {
                    Place::Slot(slot) => scene.model.card_record(slot) != InstanceRecord::EMPTY,
                    _ => false,
                });
                let own = rig.objects[&index].record(index);
                let there = after.of(&rig, index);
                assert!(
                    !shown || there.is_none_or(|record| record == own),
                    "{index} shown at {there:?}"
                );
            }
            if rig.passes(0).is_some_and(ran) {
                card = after;
            }
            rig.serve();
            if rig.is_whole() {
                break;
            }
            parts += 1;
        }
        assert!(parts > 1, "the load leaves by parts");
        for index in 0..OBJECTS {
            assert_eq!(
                card.of(&rig, index),
                Some(rig.objects[&index].record(index))
            );
        }
    });
}

/// A long load, an object moving all along: at each image a mesh is ready while the passes of that
/// image run. What the image carried is not carried again; what came since is. Only an image whose
/// arrays grew under it is carried twice, and each array of geometry doubles the room. Fault seen
/// failing: the steps and the first placements kept until an image during which nothing changed,
/// applied again by each one (request 172).
#[test]
fn an_image_applies_no_step_the_card_has() {
    within_limit(|| {
        const LOADED: u32 = 24;
        // The first placement of the object an image adds, and that of the one it moves.
        const OWN_RECORDS: usize = 2;
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let (before, given) = (rig.republished, rig.given);
        let (mut ready, mut again, mut radius) = (0, 0, 0.3);
        for rank in 0..LOADED {
            radius += 0.1;
            let ball = RenderedMesh {
                mesh: MeshSource::Shape(MeshShape::sphere(radius)),
                ..RenderedMesh::default()
            };
            let added = rig.add(4 + rank, Object::new(ball, [0.0, 0.0, -5.0]));
            let moved = rig.move_to(1, [0.0, 3.0, -8.0]);
            rig.head(0, &[added, moved]);
            let held = rig
                .shared()
                .link
                .lots
                .read(|lot| (lot.window().len(), lot.moves.len()));
            let Some((records, moves)) = held else {
                panic!("nobody holds the lot");
            };
            again += u32::from(records > OWN_RECORDS || moves > 1);
            let revision = rig.with_scene(|scene| scene.model.revision());
            rig.serve();
            ready += u32::from(rig.with_scene(|scene| scene.model.revision()) != revision);
            assert!(rig.passes(0).is_some_and(ran));
        }
        assert!(
            ready > LOADED / 2,
            "{ready} images during which a mesh is ready"
        );
        let grown = rig.given - given;
        assert!(grown < LOADED / 2, "{grown} growths");
        assert!(
            again <= grown,
            "{again} images carried again, {grown} growths"
        );
        rig.settle();
        assert_eq!(rig.republished, before, "nothing was lost");
    });
}

/// A scene grows, then rests, while something still holds the passes before the growth, and with
/// them the arrays they name: the scheduler keeps a graph replaced until every worker rested, however
/// long. The point of service does not come back for them: the graph asks it as it lets them go
/// (`PassSet::ask_at_end`), and they are given back at the first one after the last holder, which is
/// the scheduler or the test, whichever lets go last. Fault seen failing: an array still
/// held taken as work left, a turn asked every millisecond for ever (request 237).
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

/// An output shows a world no more while an image still holds its passes: nobody looks for their end,
/// which asks one point of service, and what they alone named is given back there. Fault seen failing:
/// no service asked at that end, which only a look at the clock found (request 242).
#[test]
fn the_end_of_the_passes_of_a_world_that_left_asks_one_service() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 8);
        let view = open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        let held = rig.graphs.image(rig.graph_of(0));
        assert!(held.is_some(), "the passes in force");
        assert_eq!(rig.board.close(view), Ok(()));
        // Images without the world prove the passes that follow: the graph lets the others go.
        for _ in 0..MOST_TURNS {
            rig.serve();
            let _ = rig.image(0, &[]);
        }
        for _ in 0..MOST_TURNS {
            rig.serve();
            assert_eq!(rig.left, Left::Held, "nothing to do before the end");
        }
        // What was asked before is no answer.
        let _ = rig.service_asked();
        drop(held);
        // Each form of the passes asks at its own end, and a worker lets the older ones go when it can,
        // before this one or after.
        let given_back = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            if rig.service_asked() {
                rig.serve();
            }
            rig.left == Left::Nothing
        });
        assert!(
            given_back,
            "given back at the points of service asked alone"
        );
    });
}

/// The room of an image grows, and the card refuses the passes that know it, its memory full: those in
/// force, whose buffer of records is too short, draw on, the records of a step given to them by parts.
/// Once the card takes passes again, the next growth draws with its own. Fault seen failing: every
/// image given in one piece refused by the passes in force, given up after
/// `render_graph.trial.lost_images` of them, and nothing left to draw (request 385).
#[test]
fn passes_whose_next_ones_are_refused_draw_on() {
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
        let mut lost = 0;
        for _ in 0..lost_images() * 2 {
            rig.head(0, &[crowd(200)]);
            lost += u32::from(!rig.passes(0).is_some_and(ran));
            assert!(!rig.gives_up(0));
        }
        assert_eq!(lost, 1, "the one that says how short the buffer is");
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

/// The triangles of a meshlet lowered on a scene in place: its meshes are built again, none keeps a
/// meshlet of more triangles than the passes draw, and every object is drawn again. Fault seen
/// failing: the scene kept with its meshes, which lose their last triangles (request 321).
#[test]
fn a_lower_limit_of_triangles_cuts_the_meshes_in_place_again() {
    within_limit(|| {
        const LOWER: u32 = 32;
        let mut rig = Rig::reference(Rules::default());
        let ball = RenderedMesh {
            mesh: MeshSource::Shape(MeshShape::sphere(1.0)),
            ..RenderedMesh::default()
        };
        let _ = rig.add(0, Object::new(ball, [0.0, 0.0, -8.0]));
        open(&mut rig, 0, ViewKind::Main);
        rig.settle();
        // The triangles and the meshlets of each mesh, by its source.
        let held = |rig: &Rig| {
            rig.with_scene(|scene| {
                let meshes = scene.model.meshes().iter();
                let cut =
                    meshes.map(|(_, held)| (held.key, held.triangles, held.record.meshlet_count));
                cut.collect::<Vec<_>>()
            })
        };
        let before = held(&rig);
        let loses = |&(_, triangles, meshlets): &(_, u32, u32)| triangles > meshlets * LOWER;
        assert!(before.iter().any(loses), "some would be lost: {before:?}");
        rig.cut_meshes_at(LOWER);
        rig.settle();
        let after = held(&rig);
        assert_eq!(after.len(), before.len());
        for (old, new) in before.iter().zip(&after) {
            assert_eq!((old.0, old.1), (new.0, new.1), "the same mesh, whole");
        }
        assert!(!after.iter().any(loses), "{after:?}");
        assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), 1);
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

/// Takes the lot of the images while the plan of one is made, when it is armed: its passes, recorded
/// next, find it gone.
struct LotTaker {
    shared: Arc<SharedScene>,
    armed: AtomicBool,
    taken: Lent<Vec<Arc<ImageLot>>>,
}

/// The pass of a taker, which records nothing: whether it is due is asked after the passes of the
/// scene, which come before it.
struct TakesLot(Arc<LotTaker>);

impl PassRecord for TakesLot {
    fn due(&self, _: &ImageFacts, _: &CurrentTextures<'_>) -> bool {
        if self.0.armed.load(Ordering::Relaxed) {
            let lots = &self.0.shared.link.lots;
            let _ = self.0.taken.with(|taken| taken.extend(lots.take_away()));
        }
        true
    }

    fn record(&self, _: &mut PassContext<'_>, _: Range<u32>) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// A pass that records nothing.
struct NoCommand;

impl PassRecord for NoCommand {
    fn record(&self, _: &mut PassContext<'_>, _: Range<u32>) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// What is wrong with a hook of a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookFault {
    /// Nothing.
    None,
    /// Its declaration is refused.
    Refused,
    /// It declares nothing in a section the others count on.
    Empty,
    /// It gives out a buffer it never writes.
    NeverWritten,
    /// Its pass stays after itself.
    Cycle,
}

/// A hook of a test: its section, what is wrong with it, and the name of its pass.
struct TestHook {
    section: ViewSection,
    fault: HookFault,
    taker: Option<Arc<LotTaker>>,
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
        if self.fault == HookFault::Empty {
            return Ok(());
        }
        let name = crate::view::passes::of_rank(name_key("test_hook"), view.rank);
        if self.fault == HookFault::NeverWritten {
            let bytes = u64::from(u32::BITS / u8::BITS);
            let never = set.buffer(name_key("test_never"), &DeclaredBufferDesc { bytes });
            set.export_buffer(never, Use::CopySource)
                .unwrap_or_else(|error| panic!("an export: {error}"));
        }
        let mut pass = set.pass(name);
        if self.fault == HookFault::Cycle {
            pass.anchor_after(name);
        }
        let color = pass
            .copy_to(DeclaredResource::Texture(resources.color))
            .token();
        pass.full_write(color);
        pass.record(Box::new(NoCommand));
        if let Some(taker) = &self.taker {
            let left = set.buffer(
                name_key("test_taker_left"),
                &DeclaredBufferDesc {
                    bytes: u64::from(u32::BITS / u8::BITS),
                },
            );
            set.export_buffer(left, Use::CopySource)
                .unwrap_or_else(|error| panic!("an export: {error}"));
            let mut pass = set.pass(name_key("test_taker"));
            // Reads what is drawn of the scene, so that the graph puts it after.
            pass.copy_from(DeclaredResource::Texture(resources.visibility));
            let left = pass.copy_to(DeclaredResource::Buffer(left)).token();
            pass.full_write(left).optional().keeps_output();
            pass.record(Box::new(TakesLot(Arc::clone(taker))));
        }
        if self.fault == HookFault::Refused {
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
            fault: HookFault::Refused,
            taker: None,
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

/// A hook whose passes the graph can declare but not order is left out and said, as one that fails:
/// a light that writes nothing, a buffer given out and never written, a pass that waits for itself.
/// Every view is drawn, with its own passes and with the hooks that hold. Fault seen failing: the hook
/// tried by its declaration alone, the whole form refused by the graph and no view drawn (request 171).
#[test]
fn a_hook_the_graph_cannot_order_is_left_out_alone() {
    for (section, fault) in [
        (ViewSection::Lighting, HookFault::Empty),
        (ViewSection::Helpers, HookFault::NeverWritten),
        (ViewSection::AfterGeometry, HookFault::Cycle),
    ] {
        within_limit(move || {
            let mut rig = Rig::reference(Rules::default());
            fill(&mut rig, 4);
            // In place before the hook at fault: it holds all the same.
            let unrun = unrun(&rig.device);
            rig.watch(unrun.views.shade_plain);
            let wrong = rig.hooks.add(Box::new(TestHook {
                section,
                fault,
                taker: None,
            }));
            let views = [ViewKind::Main, ViewKind::Editor].map(|kind| open(&mut rig, 0, kind));
            rig.settle();
            assert_eq!(passes(&rig, 0, PLAIN_LIGHT).len(), views.len(), "{fault:?}");
            assert_eq!(passes(&rig, 0, "test_probe").len(), views.len());
            assert!(passes(&rig, 0, "test_hook").is_empty());
            for view in views {
                let said = |left: &&LeftOut| left.view == view;
                let mut said = rig.left_out.iter().filter(said);
                assert!(said.any(|left| left.hook == wrong && left.section == section));
                assert!(said.all(|left| left.hook == wrong));
            }
            assert!(rig.image(0, &[]).is_some_and(ran));
        });
    }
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
            fault: HookFault::None,
            taker: None,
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

/// What each view of the output 0 asks and has.
fn asked_and_granted(rig: &Rig) -> Vec<(u32, u32)> {
    let rooms = rig.rooms(0).into_iter();
    rooms.map(|room| (room.asked, room.granted)).collect()
}

/// Two views of one output have each the room they ask, one after the other in the list, and one
/// that asks none follows the setting; each change is declared to the graph. Fault to see failing:
/// the common setting given to every view.
#[test]
fn two_views_of_an_output_have_each_their_room() {
    within_limit(|| {
        const COMMON: u32 = 2_048;
        let mut rig = Rig::reference(Rules {
            visible_meshlets: Some(COMMON),
            ..Rules::default()
        });
        fill(&mut rig, 4);
        let views = [ViewKind::Main, ViewKind::Editor].map(|kind| open(&mut rig, 0, kind));
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(COMMON, COMMON); 2]);
        let given = rig.given;
        rig.ask_room(views[0], Some(1_024));
        rig.ask_room(views[1], Some(4_096));
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(1_024, 1_024), (4_096, 4_096)]);
        assert_eq!(rig.given, given + 1);
        assert!(rig.image(0, &[]).is_some_and(ran));
        // The setting moves the view that follows it alone.
        rig.ask_room(views[1], None);
        rig.rules.visible_meshlets = Some(COMMON * 2);
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(1_024, 1_024), (4_096, 4_096)]);
        rig.rules.visible_meshlets = Some(COMMON);
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(1_024, 1_024), (COMMON, COMMON)]);
        assert!(rig.reduced.is_empty());
    });
}

/// A room out of the bounds of the list is refused. Fault to see failing: a view of no room taken,
/// which draws nothing.
#[test]
fn a_room_out_of_its_bounds_is_refused() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        let view = open(&mut rig, 0, ViewKind::Main);
        let views = rig.views();
        for room in [0, 1_023, 33_554_433] {
            let change = ViewChange {
                rules: Some(ViewRules {
                    visible_capacity: Some(room),
                    ..ViewRules::default()
                }),
                ..ViewChange::default()
            };
            assert_eq!(views.set_view(view, change), Err(RenderError::ViewInvalid));
        }
    });
}

/// Views that ask more than they share: the one that asks the most has less, which is said once; all
/// of it comes back alone as they hold together. Faults to see failing: the list declared past its
/// bound; the event sent at each point of service; the room left reduced.
#[test]
fn a_list_past_its_bound_is_said_and_repaired() {
    within_limit(|| {
        const BOUND: u32 = 6_000;
        let mut rig = Rig::reference(Rules {
            visible_total: Some(BOUND),
            ..Rules::default()
        });
        fill(&mut rig, 4);
        let views = [ViewKind::Main, ViewKind::Editor].map(|kind| open(&mut rig, 0, kind));
        rig.ask_room(views[0], Some(1_024));
        rig.ask_room(views[1], Some(8_192));
        rig.settle();
        let reduced = [(1_024, 1_024), (8_192, BOUND - 1_024)];
        assert_eq!(asked_and_granted(&rig), reduced);
        let said: Vec<_> = rig.reduced.iter().map(|room| room.view).collect();
        assert_eq!(said, [views[1]], "once");
        assert!(rig.image(0, &[]).is_some_and(ran));

        rig.rules.visible_total = None;
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(1_024, 1_024), (8_192, 8_192)]);
        assert_eq!(rig.reduced.len(), 1);
        rig.rules.visible_total = Some(BOUND);
        rig.settle();
        assert_eq!(asked_and_granted(&rig), reduced);
        assert_eq!(rig.reduced.len(), 2, "said again");
    });
}

/// The room of a pane is that of its view, and leaves the rules a command gave it. Fault to see
/// failing: every rule put back with the room.
#[test]
fn a_pane_gives_its_view_a_room() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        fill(&mut rig, 4);
        rig.serve();
        let views = rig.views();
        let mut shown = PaneView::new(name_key("pane"));
        let mut full = pane(&rig, [64, 48]);
        full.visible_capacity = Some(1_024);
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(1_024, 1_024)]);
        let Some(view) = shown.view() else {
            panic!("the pane shown has its view");
        };
        let change = ViewChange {
            rules: Some(ViewRules {
                occlusion: false,
                visible_capacity: Some(4_096),
                ..ViewRules::default()
            }),
            ..ViewChange::default()
        };
        assert_eq!(views.set_view(view, change), Ok(()));
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        rig.settle();
        assert_eq!(
            asked_and_granted(&rig),
            [(4_096, 4_096)],
            "the command stays"
        );
        full.visible_capacity = Some(2_048);
        assert_eq!(shown.follow(&views, Some(&full), at(0.0)), Ok(()));
        rig.settle();
        assert_eq!(asked_and_granted(&rig), [(2_048, 2_048)]);
        let rules = views
            .board()
            .with(|table| table.get(view).map(|desc| desc.rules));
        assert_eq!(rules.map(|rules| rules.occlusion), Ok(false));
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
        visible_capacity: None,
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
