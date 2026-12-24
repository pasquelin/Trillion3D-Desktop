//! The tests of the model of the scene: the values of the steps in, the slots, the records and the
//! facts out. No card: what the shaders do of it is tested where they run.

use core::num::NonZeroU32;

use t3dd_alloc::declare_account;
use t3dd_base::RawHandle;
use t3dd_frame::publish::TransformRecord;
use t3dd_math::{Quat, Vec3, WorldPosition};

use super::*;
use crate::component::{MeshShape, MeshSource, RenderedMesh};
use crate::scene::meshes::MeshOnCard;

/// The slots of a block of these tests.
const BLOCK: u32 = 8;

/// A budget that grants every growth.
const GRANT: fn(&SceneRoom) -> Growth = |_| Growth::Granted;

fn scene_with(headroom_permille: u32, waiting_capacity: u32) -> SceneModel {
    let (Ok(records), Ok(sources)) = (
        declare_account("render.scene.records"),
        declare_account("render.scene.mesh_sources"),
    ) else {
        panic!("the accounts of the scene");
    };
    let mut scene = SceneModel::new(SceneSetup {
        block_slots: BLOCK,
        headroom_permille,
        waiting_capacity,
        records,
        sources,
    });
    scene.serve(0, &mut { GRANT });
    scene
}

fn scene() -> SceneModel {
    scene_with(250, 64)
}

fn entity(index: u32, generation: u32) -> RawHandle {
    let Some(generation) = NonZeroU32::new(generation) else {
        panic!("a generation is never zero");
    };
    RawHandle::new(index, generation)
}

fn mesh(radius: f32) -> RenderedMesh {
    RenderedMesh {
        mesh: MeshSource::Shape(MeshShape::sphere(radius)),
        ..RenderedMesh::default()
    }
}

fn row(kind: DeltaKind, entity: RawHandle, radius: f32) -> DrawDelta {
    DrawDelta::of_row(kind, entity, &mesh(radius), None)
}

fn add(index: u32) -> DrawDelta {
    row(DeltaKind::Add, entity(index, 1), 1.0)
}

fn placed(instance: u32) -> TransformRecord {
    TransformRecord::new(
        instance,
        0,
        WorldPosition::default(),
        Quat::IDENTITY,
        Vec3::ONE,
    )
}

/// Applies one step; whether it was applied.
fn step(
    scene: &mut SceneModel,
    number: u64,
    head: &[DrawDelta],
    rows: &[DrawDelta],
    placements: &[TransformRecord],
) -> bool {
    if !scene.begin_step(number, false) {
        return false;
    }
    scene.take_head(head);
    scene.take_rows(rows);
    scene.note_placements(placements);
    scene.end_step();
    true
}

/// An instance added reaches the card once, with a placement to take; one that only moves sends
/// no record. Fault to see failing: the record listed at each step.
#[test]
fn an_added_instance_sends_its_record_once() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(3)], &[]));
    let Place::Slot(slot) = scene.place(3) else {
        panic!("the instance has a slot");
    };
    assert_eq!(scene.records_to_send().len(), 1);
    assert_eq!(scene.entities_to_send().collect::<Vec<_>>(), [(3, slot)]);
    assert_eq!(
        scene.moves_to_send().collect::<Vec<_>>(),
        [PlacementMove {
            from: NONE,
            to: slot
        }]
    );
    scene.sent();
    assert!(!scene.has_changes());
    scene.begin_image(2);
    assert!(step(&mut scene, 2, &[], &[], &[placed(3)]));
    assert!(!scene.has_changes());
    assert_eq!(scene.facts().last_render_move_step, Some(2));
}

/// One instance moved among 100 000: the scene sends nothing for it but its 64 bytes of
/// placement. Fault to see failing: the records of the scene listed again at each image.
#[test]
fn one_moved_instance_changes_nothing_of_the_scene() {
    use crate::scene::step_records::StepPlan;

    const COUNT: u32 = 100_000;
    let mut scene = scene();
    // The first publication is lost for want of room, then the scene has it.
    let all: Vec<DrawDelta> = (0..COUNT).map(add).collect();
    for number in 1..=2 {
        scene.begin_image(number);
        assert!(step(&mut scene, number, &[], &all, &[]));
        scene.serve(number, &mut { GRANT });
    }
    assert_eq!(scene.instances(), COUNT);
    scene.sent();
    scene.begin_image(3);
    let moved = [placed(77_777)];
    assert!(step(&mut scene, 3, &[], &[], &moved));
    let mut plan = StepPlan::default();
    plan.reserve(1);
    plan.add_step(0, [0, moved.len()].into_iter(), 4_096, 4_096);
    assert!(!scene.has_changes());
    assert_eq!(plan.records(), 1);
    assert_eq!(size_of_val(&moved), 64);
}

/// A step is applied once per device, whichever output takes it again. Fault to see failing: the
/// number of the step not compared.
#[test]
fn a_step_is_applied_once_per_device() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 5, &[], &[add(1)], &[]));
    let facts = scene.facts();
    assert!(!step(&mut scene, 5, &[], &[add(2)], &[]));
    assert!(!step(&mut scene, 4, &[], &[add(2)], &[]));
    assert_eq!(scene.facts(), facts);
    assert_eq!(scene.instances(), 1);
}

/// Added then removed before the card was told: it never enters the scene, and is counted; its
/// slot is free at once. Fault to see failing: its slot sent to rest.
#[test]
fn add_and_remove_in_one_step_never_enters() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1)], &[]));
    let gone = [DrawDelta::removed(entity(1, 1))];
    assert!(step(&mut scene, 2, &gone, &[], &[]));
    assert_eq!(scene.counts().never_entered, 1);
    assert_eq!(scene.instances(), 0);
    assert_eq!(scene.moves_to_send().count(), 0);
    assert!(
        scene
            .records_to_send()
            .all(|(_, record)| record == InstanceRecord::EMPTY)
    );
}

/// A new entity at the index of one destroyed in the same step takes another slot, and no
/// placement of the former one. Fault to see failing: the generation not compared.
#[test]
fn vanished_then_reborn_index_takes_a_new_slot() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1)], &[]));
    scene.sent();
    let before = scene.place(1);
    scene.begin_image(2);
    let gone = [DrawDelta::removed(entity(1, 1))];
    let born = [row(DeltaKind::Add, entity(1, 2), 2.0)];
    assert!(step(&mut scene, 2, &gone, &born, &[]));
    let after = scene.place(1);
    assert_ne!(after, before);
    assert_eq!(
        scene.moves_to_send().collect::<Vec<_>>(),
        [PlacementMove {
            from: NONE,
            to: after.word()
        }]
    );
    assert_eq!(scene.instances(), 1);
}

/// The component removed then given again in one step: a new slot, which takes the placement of
/// the old one, since no step publishes it again. Fault to see failing: the place it comes from
/// left out.
#[test]
fn a_component_given_again_keeps_its_placement() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1)], &[]));
    scene.sent();
    let before = scene.place(1);
    scene.begin_image(2);
    let gone = [DrawDelta::removed(entity(1, 1))];
    let again = [row(DeltaKind::Changed, entity(1, 1), 1.0)];
    assert!(step(&mut scene, 2, &gone, &again, &[]));
    let after = scene.place(1);
    assert_ne!(after, before);
    assert_eq!(
        scene.moves_to_send().collect::<Vec<_>>(),
        [PlacementMove {
            from: before.word(),
            to: after.word()
        }]
    );
}

/// A changed row whose source is the one kept searches no mesh; another source does. Fault to see
/// failing: a search at each change.
#[test]
fn a_changed_row_keeps_its_mesh_source() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1)], &[]));
    let searches = scene.meshes().searches();
    let mut tinted = mesh(1.0);
    tinted.tint = [0.0, 1.0, 0.0];
    let changed = [DrawDelta::of_row(
        DeltaKind::Changed,
        entity(1, 1),
        &tinted,
        None,
    )];
    assert!(step(&mut scene, 2, &[], &changed, &[]));
    assert_eq!(scene.meshes().searches(), searches);
    assert_eq!(scene.counts().sources_kept, 1);
    let other = [row(DeltaKind::Changed, entity(1, 1), 2.0)];
    assert!(step(&mut scene, 3, &[], &other, &[]));
    assert_eq!(scene.meshes().searches(), searches + 1);
}

/// An entity without a place moves: no fact of the scene changes. Fault to see failing: the sum
/// of the lengths of the lanes taken for the fact.
#[test]
fn a_moving_entity_without_a_place_keeps_the_view_held() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1)], &[placed(1)]));
    let facts = scene.facts();
    // A light and a camera move; an entity the render does not hold is destroyed.
    let gone = [DrawDelta::header(false), DrawDelta::removed(entity(7, 1))];
    assert!(step(&mut scene, 2, &gone, &[], &[placed(5), placed(6)]));
    assert_eq!(scene.facts().scene_version, facts.scene_version);
    assert_eq!(
        scene.facts().last_render_move_step,
        facts.last_render_move_step
    );
    assert!(step(&mut scene, 3, &[], &[], &[placed(5), placed(1)]));
    assert_eq!(scene.facts().last_render_move_step, Some(3));
}

/// A complete publication takes out what it does not name, and keeps the slot of what it names;
/// that of an empty world empties the scene. Fault to see failing: the instances not named kept.
#[test]
fn complete_channel_publication_drops_absent_instances() {
    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1), add(2)], &[]));
    scene.sent();
    let kept = scene.place(2);
    let head = [DrawDelta::header(true)];
    assert!(step(&mut scene, 2, &head, &[add(2)], &[]));
    assert_eq!(scene.place(1), Place::None);
    assert_eq!(scene.place(2), kept);
    let version = scene.facts().scene_version;
    assert!(step(&mut scene, 3, &head, &[], &[]));
    assert_eq!(scene.instances(), 0);
    assert_eq!(scene.facts().scene_version, version + 1);
}

/// A burst past the margin waits, then takes slots with the placement it received while it
/// waited; nothing is lost. Fault to see failing: the waiting instances forgotten at the growth.
#[test]
fn burst_beyond_headroom_loses_nothing() {
    let mut scene = scene();
    // One entity of a high index: the table of the entities grows past the slots.
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(BLOCK * 3 - 1)], &[]));
    assert!(scene.serve(1, &mut { GRANT }).republish);
    assert_eq!(scene.capacity(), BLOCK * 2);
    let burst: Vec<DrawDelta> = (0..BLOCK * 3).map(add).collect();
    scene.begin_image(2);
    assert!(step(&mut scene, 2, &[], &burst, &[]));
    assert_eq!((scene.instances(), scene.waiting()), (BLOCK * 2, BLOCK));
    scene.sent();
    let served = scene.serve(2, &mut { GRANT });
    assert_eq!(served.placed, BLOCK);
    assert!(!served.republish);
    assert_eq!((scene.instances(), scene.waiting()), (BLOCK * 3, 0));
}

/// Two instances that wait get their slots at the point of service, each with the placement its
/// waiting place received. Fault to see failing: the move from the waiting place left out.
#[test]
fn a_waiting_instance_keeps_the_placement_it_received() {
    let mut scene = scene_with(0, 4);
    scene.begin_image(1);
    let full: Vec<DrawDelta> = (0..BLOCK).map(add).collect();
    assert!(step(&mut scene, 1, &[], &full, &[]));
    // One leaves and its slot rests: its index comes back as another entity, with no slot left.
    scene.sent();
    scene.begin_image(2);
    let gone = [DrawDelta::removed(entity(3, 1))];
    let born = [row(DeltaKind::Add, entity(3, 2), 1.0)];
    assert!(step(&mut scene, 2, &gone, &born, &[placed(3)]));
    let waiting = scene.place(3);
    let Place::Waiting(case) = waiting else {
        panic!("{waiting:?}: no slot is free");
    };
    // The entity born, not the one whose index it takes.
    assert_eq!(scene.waiting_generation(case), Some(2));
    assert_eq!(scene.moves_to_send().count(), 1);
    scene.sent();
    let served = scene.serve(1, &mut { GRANT });
    assert_eq!(served.placed, 1);
    assert_eq!(scene.waiting(), 0);
    assert_eq!(
        scene.moves_to_send().collect::<Vec<_>>(),
        [PlacementMove {
            from: waiting.word(),
            to: scene.place(3).word()
        }]
    );
}

/// An instance made again in one step, no slot being free, waits with the placement it had: the
/// steps bring none for one that does not move. Fault to see failing: the place it comes from
/// forgotten as it waits.
#[test]
fn an_instance_made_again_waits_with_its_placement() {
    let mut scene = scene_with(0, 4);
    scene.begin_image(1);
    let full: Vec<DrawDelta> = (0..BLOCK).map(add).collect();
    assert!(step(&mut scene, 1, &[], &full, &[]));
    scene.sent();
    let before = scene.place(3).word();
    scene.begin_image(2);
    let gone = [DrawDelta::removed(entity(3, 1))];
    assert!(step(&mut scene, 2, &gone, &[add(3)], &[]));
    let waiting = scene.place(3);
    assert!(matches!(waiting, Place::Waiting(_)));
    let moved = |from: u32, to: Place| PlacementMove {
        from,
        to: to.word(),
    };
    assert_eq!(
        scene.moves_to_send().collect::<Vec<_>>(),
        [moved(before, waiting)]
    );
    // Given a slot before an image left: still from where it was.
    scene.serve(2, &mut { GRANT });
    let slot = scene.place(3);
    assert!(matches!(slot, Place::Slot(_)));
    assert_eq!(
        scene.moves_to_send().collect::<Vec<_>>(),
        [moved(before, slot)]
    );
}

/// The card holds a larger room than the scene when it refuses the next one: the scene takes that
/// one, and asks the instances lost again. Fault to see failing: nothing taken of a growth refused.
#[test]
fn a_refused_growth_leaves_the_room_the_card_holds() {
    let mut scene = scene_with(0, 0);
    let held = SceneRoom {
        slots: BLOCK * 3,
        ..scene.room()
    };
    scene.begin_image(1);
    let burst: Vec<DrawDelta> = (0..BLOCK * 4).map(add).collect();
    assert!(step(&mut scene, 1, &[], &burst, &[]));
    let served = scene.serve(1, &mut |_| Growth::Refused(held));
    assert!(served.over_budget);
    assert_eq!(scene.capacity(), BLOCK * 3);
    // Its instances lost come back in it, once.
    assert!(served.republish);
    assert!(!scene.serve(2, &mut |_| Growth::Refused(held)).republish);
}

/// The table of the entities alone was larger on the card: the instances it had no place for come
/// back. Fault to see failing: the slots alone looked at.
#[test]
fn a_larger_table_of_entities_brings_back_what_it_lost() {
    let mut scene = scene_with(0, 0);
    let held = SceneRoom {
        entities: BLOCK * 4,
        ..scene.room()
    };
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(BLOCK * 2)], &[]));
    assert!(scene.serve(1, &mut |_| Growth::Refused(held)).republish);
    assert_eq!(scene.capacity(), BLOCK);
}

/// An instance without a room is counted once, however many steps name it. Fault to see failing: the
/// room asked grows with each step.
#[test]
fn an_instance_lost_again_asks_no_more_room() {
    let mut scene = scene_with(0, 0);
    scene.begin_image(1);
    let burst: Vec<DrawDelta> = (0..=BLOCK).map(add).collect();
    assert!(step(&mut scene, 1, &[], &burst, &[]));
    let wanted = scene.room_wanted();
    for number in 2..60 {
        assert!(step(&mut scene, number, &[], &[add(BLOCK)], &[]));
    }
    assert_eq!(scene.room_wanted(), wanted);
}

/// The budget refuses: it is said once, no publication is asked, and what waits is taken once the
/// budget allows it. Fault to see failing: the refusal said at each point of service.
#[test]
fn a_refused_growth_is_said_once_and_loses_nothing() {
    let mut scene = scene_with(0, 0);
    scene.begin_image(1);
    let burst: Vec<DrawDelta> = (0..BLOCK * 2).map(add).collect();
    assert!(step(&mut scene, 1, &[], &burst, &[]));
    assert_eq!(scene.counts().lost, u64::from(BLOCK));
    let refused = scene.serve(1, &mut |_| Growth::Refused(SceneRoom::default()));
    assert!(refused.over_budget && !refused.republish);
    let again = scene.serve(1, &mut |_| Growth::Refused(SceneRoom::default()));
    assert!(!again.over_budget && !again.republish);
    let granted = scene.serve(1, &mut { GRANT });
    assert!(granted.republish);
    assert!(scene.capacity() >= BLOCK * 2);
}

/// The arrays on their way to the card: the scene keeps its room, asks no publication, says no
/// refusal, and asks once the room is there. Fault to see failing: the publication asked before the
/// room is there, lost again at each image.
#[test]
fn a_growth_on_its_way_waits_without_a_word() {
    let mut scene = scene_with(0, 0);
    scene.begin_image(1);
    let burst: Vec<DrawDelta> = (0..BLOCK * 2).map(add).collect();
    assert!(step(&mut scene, 1, &[], &burst, &[]));
    let before = scene.room();
    let mut asked = SceneRoom::default();
    let later = scene.serve(1, &mut |room| {
        asked = *room;
        Growth::Later(SceneRoom::default())
    });
    assert!(!later.over_budget && !later.republish);
    assert_eq!(scene.room(), before);
    assert_eq!(asked, scene.room_wanted());
    assert!(scene.serve(1, &mut { GRANT }).republish);
    assert_eq!(scene.room(), asked);
}

/// An instance whose mesh is not on the card draws nothing, and is counted. Fault to see failing:
/// the count of the meshes given for that of the instances.
#[test]
fn a_mesh_on_its_way_is_counted_by_instance() {
    use crate::shaders::generated::MeshRecord;

    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(1), add(2)], &[]));
    assert_eq!(scene.mesh_pending(), 2);
    let mut built = Vec::new();
    scene.meshes_mut().take_wanted(|work| built.push(work.mesh));
    let record = MeshRecord {
        meshlet_count: 1,
        ..MeshRecord::default()
    };
    for mesh in built {
        assert!(scene.meshes_mut().built(
            mesh,
            Ok(MeshOnCard {
                record,
                triangles: 0,
                bytes: 0,
            })
        ));
    }
    assert_eq!(scene.mesh_pending(), 0);
}

/// A scene many objects left holds blocks past its need; one just grown holds none. Faults to see
/// failing: the slots of the margin given back, which the next object asks again; a part of a block
/// counted.
#[test]
fn a_scene_objects_left_has_slots_to_spare() {
    let mut scene = scene();
    assert_eq!(scene.spare_slots(), 0);
    // One entity of a high index: the table of the entities grows past the slots.
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(BLOCK * 6 - 1)], &[]));
    scene.serve(1, &mut { GRANT });
    let rows: Vec<DrawDelta> = (0..BLOCK * 6).map(add).collect();
    scene.begin_image(2);
    assert!(step(&mut scene, 2, &[], &rows, &[]));
    scene.sent();
    scene.serve(2, &mut { GRANT });
    assert_eq!(scene.instances(), BLOCK * 6);
    assert_eq!(scene.spare_slots(), 0, "what was asked");
    let gone: Vec<DrawDelta> = (0..BLOCK * 6)
        .map(|index| DrawDelta::removed(entity(index, 1)))
        .collect();
    scene.begin_image(3);
    assert!(step(&mut scene, 3, &gone, &[], &[]));
    scene.sent();
    scene.serve(3, &mut { GRANT });
    let spare = scene.spare_slots();
    assert!(spare > 0 && spare.is_multiple_of(BLOCK), "{spare}");
    assert_eq!(scene.capacity() - spare, BLOCK, "the margin");
}

/// 88 bytes an instance on the card, 4 an entity; on the processor 16 bytes of source a slot.
/// Fault to see failing: an array left out of the sum.
#[test]
fn scene_memory_is_its_arrays() {
    let scene = scene();
    let memory = scene.memory();
    let slots = u64::from(scene.capacity());
    assert_eq!(
        memory.card_records + memory.card_placements + memory.card_ranks,
        slots * 88
    );
    assert_eq!(memory.card_entities, slots * 4);
    assert_eq!(memory.sources, slots * 16);
}

/// Once warm, the model allocates nothing: instances added, changed, removed and moved, in the
/// margin. The whole image is counted by `image_allocates_nothing_once_warm`. Fault to see failing:
/// the list of the leaving instances without its room.
#[test]
fn the_model_allocates_nothing_once_warm() {
    let mut scene = scene_with(4_000, 16);
    let base: Vec<DrawDelta> = (0..64).map(add).collect();
    for number in 1..=3 {
        scene.begin_image(number);
        assert!(step(&mut scene, number, &[], &base, &[]));
        scene.serve(number, &mut { GRANT });
        scene.sent();
    }
    let gone: Vec<DrawDelta> = (0..32)
        .map(|index| DrawDelta::removed(entity(index, 1)))
        .collect();
    let born: Vec<DrawDelta> = (0..32)
        .map(|index| row(DeltaKind::Add, entity(index, 2), 3.0))
        .collect();
    let moved: Vec<TransformRecord> = (0..64).map(placed).collect();
    let made = t3dd_base::test_support::allocations_of!(|| {
        scene.begin_image(4);
        assert!(step(&mut scene, 4, &gone, &born, &moved));
        assert_eq!(scene.records_to_send().len(), 64);
        scene.sent();
    });
    assert_eq!(made, 0);
}

/// An entity that enters or leaves what the processor interpolates, at the place it was, changes
/// nothing of the scene: no record, no slot, no copy of a placement. Fault to see failing: the
/// record of an instance sent again for a flag of the processor.
#[test]
fn cpu_membership_change_does_not_make_a_mover() {
    use t3dd_frame::publish::flags::{CPU_IN, CPU_MEMBER, CPU_OUT};

    let mut scene = scene();
    scene.begin_image(1);
    assert!(step(&mut scene, 1, &[], &[add(3)], &[]));
    scene.sent();
    let place = scene.place(3);
    for (number, flags) in (2..).zip([CPU_IN | CPU_MEMBER, CPU_MEMBER, CPU_OUT]) {
        let said = TransformRecord::new(
            3,
            flags,
            WorldPosition::default(),
            Quat::IDENTITY,
            Vec3::ONE,
        );
        scene.begin_image(number);
        assert!(step(&mut scene, number, &[], &[], &[said]));
        assert!(!scene.has_changes());
        assert_eq!(scene.moves_to_send().count(), 0);
        assert_eq!(scene.place(3), place);
    }
}
