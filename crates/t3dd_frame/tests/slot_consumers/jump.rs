//! A jump that moves nothing, from the step that marks it to what a consumer receives
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A21.3): the propagation marks the row, the publication says it once and clears the jump.

use t3dd_frame::conductor::OutputRedraw;
use t3dd_frame::publish::flags;

use super::l2_common::within;
use super::{FIRST_HOP, Shape, add_consumers_view, inscribe, rig_of, scene, trial};

/// Fixed (test): the step the entity jumps at, in place, before the step it moves at.
const JUMP: u64 = 2;

/// Fixed (test): the steps played.
const STEPS: u64 = 10;

#[test]
fn a_jump_in_place_is_published_once() {
    within(|| {
        // One entity moves, once, at the step `FIRST_HOP`.
        let (world, _, entities) = scene(1);
        let (mut rig, track, start) = rig_of(world, false);
        let (output, generation, _) =
            add_consumers_view(&mut rig, OutputRedraw::Continuous, start);
        let consumer = inscribe(&mut rig, output, generation, Shape::of("scene"), start);
        let Some(&entity) = entities.last() else {
            panic!("an entity that moves");
        };
        trial::play(&mut rig, start, 0..JUMP);
        let marked = rig.home_lot(track).world.mark_jump_now(entity);
        assert_eq!(marked.ok(), Some(true), "marked, its placement unchanged");
        trial::play(&mut rig, start, JUMP..STEPS);
        assert_eq!(
            rig.home_lot(track).world.jumped(entity).ok(),
            Some(false),
            "cleared once published"
        );
        let index = entity.raw().index();
        let seen = consumer.seen();
        // The records of the entity past the complete publication, each with its step.
        let said: Vec<(u64, bool)> = seen
            .slots
            .iter()
            .filter(|slot| !slot.already)
            .flat_map(|slot| slot.ticks.iter().zip(&slot.completes).zip(&slot.records))
            .filter(|((_, complete), _)| !**complete)
            .flat_map(|((&tick, _), records)| {
                records
                    .iter()
                    .filter(|&&(instance, _)| instance == index)
                    .map(move |&(_, said)| (tick, said & flags::TELEPORT != 0))
            })
            .collect();
        assert_eq!(
            said,
            [(JUMP, true), (FIRST_HOP, false)],
            "the jump once, then a movement that is none"
        );
    });
}
