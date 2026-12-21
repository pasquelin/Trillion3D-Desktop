//! The lanes of a deferred writer are evened at each application (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment
//! 84): once one participant wrote a round of births and ends, a participant that never wrote as
//! much — the share of the blocks between the participants changes from one step to the next —
//! finds the room it needs, and its task allocates nothing.

#[path = "common/holders.rs"]
mod holders;
#[path = "common/rounds.rs"]
mod rounds;

use holders::holders_of;
use rounds::{MEASURED, WARM};

use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_ecs::test_support::test_rules;
use t3dd_ecs::{
    Component, EcsError, EntityHandle, ReflectedValues, SystemId, TypeRegistry, World, WriterId,
    component_set,
};
use t3dd_reflect::Reflect;

/// A count, the one type of the births.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "even.count")]
struct Count(u32);

/// The types of the tests.
static EVEN: t3dd_ecs::ComponentSet = component_set!(even: Count);

/// Fixed (test): the participants of the writer, so its lanes.
const LANES: u32 = 4;

/// Fixed (test): the births, and the ends, of a round.
const PER_ROUND: u32 = 16;

/// A world of the types of the tests, its structure log at the floor of `ecs.log.max_bytes`, so
/// that its rings reach their bound within the warm rounds, and its writer of `LANES` lanes.
fn world() -> Result<(World, WriterId), EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&EVEN);
    let mut rules = test_rules();
    rules.log_max_bytes = *t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_RANGE.start();
    let mut world = World::new(&types.freeze()?, &rules)?;
    world.set_lanes(LANES)?;
    let writer = world.add_writer(SystemId(t3dd_tasks::NodeRank(1)))?;
    Ok((world, writer))
}

/// One round written in the lane of `participant` and applied: `PER_ROUND` births, and the end
/// of each entity of `ending`.
fn round(
    world: &mut World,
    writer: WriterId,
    participant: u32,
    ending: &[EntityHandle],
) -> Result<(), EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, participant, 0, &mut |deferred| {
        for at in 0..PER_ROUND {
            deferred.create(&mut ReflectedValues(&[(Count::DECL, &Count(at))]));
        }
        for &entity in ending {
            deferred.destroy(entity);
        }
    })?;
    world.write_queued_now()?;
    Ok(())
}

#[test]
fn a_participant_that_never_wrote_as_much_allocates_nothing() -> Outcome {
    let (mut world, writer) = world()?;
    let mut state = t3dd_ecs::query::QueryState::<&Count>::new(world.types())?;
    let mut ending = Vec::with_capacity(PER_ROUND as usize * 2);
    for _ in 0..WARM {
        holders_of(&mut world, &mut state, &mut ending)?;
        round(&mut world, writer, 0, &ending)?;
    }
    // Every lane but the first never wrote: each round on the next participant, in turn.
    for at in 1..=MEASURED {
        let participant = at % LANES;
        holders_of(&mut world, &mut state, &mut ending)?;
        let mut outcome = Ok(());
        let allocations =
            allocations_of!(|| outcome = round(&mut world, writer, participant, &ending));
        outcome?;
        assert_eq!(
            allocations, 0,
            "round {at}, the lane of participant {participant}"
        );
    }
    Ok(())
}
