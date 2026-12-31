//! The world a game action writes (`PlayWorld`): in a world in `remote`, a value written on an
//! entity of another machine that is not predicted here is refused and counted, the authority's
//! value standing; on its own entity, on an entity predicted here, or in a world in `off`, it is
//! written.

use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_base::{IdSource, SessionSeed};
use t3dd_command::test_support::CountingSink;
use t3dd_command::{command_args, run_sent};
use t3dd_ecs::commands::PlayWorld;
use t3dd_ecs::test_support::{reflected, type_key};
use t3dd_ecs::{
    Authority, AuthorityCheck, Component, ComponentDecl, EntityHandle, MachineId, Predicted,
    ReflectedValues, StorageShare, World,
};
use t3dd_reflect::Reflect;

use crate::support::{Bench, Health, Visible};

/// The arguments of `game.heal`: the entity healed and its new count of life.
#[command_args]
#[reflect(name = "game.heal_args", default)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealArgs {
    /// The entity.
    pub entity: EntityHandle,
    /// Its new count of life.
    #[reflect(range(0..=1000))]
    pub health: u32,
}

impl Default for HealArgs {
    fn default() -> Self {
        Self {
            entity: EntityHandle::DANGLING,
            health: 0,
        }
    }
}

/// The game action of the tests.
#[t3dd_command::command_set(module = "game")]
pub mod game {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    use t3dd_ecs::commands::PlayWorld;

    use super::HealArgs;
    use crate::support::Health;

    /// Heal an entity: its count of life set.
    #[command(name = "game.heal.set", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"entity": "0v1", "health": 10}"#))]
    pub fn heal(args: HealArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        PlayWorld::of(ctx)?.insert(args.entity, Health(args.health))?;
        Ok(NoResult::default())
    }

    /// What `game.heal.set` would change.
    #[plan]
    pub fn heal_plan(_args: &HealArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// An entity of the machine `owner` with a count of life of 1, predicted here when `predicted`.
fn owned(
    world: &mut World,
    owner: u32,
    predicted: bool,
) -> Result<EntityHandle, t3dd_ecs::EcsError> {
    let authority = Authority {
        owner: MachineId(owner),
    };
    let mut values: Vec<(&'static ComponentDecl, &dyn Reflect)> =
        vec![(Health::DECL, &Health(1)), (Authority::DECL, &authority)];
    if predicted {
        values.push((Predicted::DECL, &Predicted));
    }
    let entity = world.create_now(&mut ReflectedValues(&values))?;
    if predicted {
        world.set_enabled_now(entity, type_key::<Predicted>(world)?, true)?;
    }
    Ok(entity)
}

/// The count of life of `entity`.
fn health(world: &World, entity: EntityHandle) -> Outcome<u32> {
    Ok(reflected::<Health>(world, entity)?.0)
}

/// A registry of the core commands and of those of the game.
fn game_registry() -> Outcome<t3dd_command::Registry> {
    Ok(t3dd_command::test_support::test_registry(
        &[&t3dd_command::CORE_SET, &game::SET],
        Vec::new(),
    )?)
}

#[test]
fn remote_world_refuses_foreign_value_writes() -> Outcome {
    let registry = game_registry()?;
    let mut sink = CountingSink::new(&registry, IdSource::new(SessionSeed(0x18), 0)?);
    let mut bench = Bench::new()?;
    let world = &mut bench.world;
    world.set_local_machine(MachineId(1))?;
    let mine = owned(world, 1, false)?;
    let foreign = owned(world, 2, false)?;
    let predicted = owned(world, 2, true)?;
    let heal = |world: &mut World, sink: &mut CountingSink<'_>, entity| {
        run_sent::<game::HealCommand>(&HealArgs { entity, health: 9 }, world, sink);
    };
    // In `off`, every write goes through.
    heal(world, &mut sink, foreign);
    assert_eq!(health(world, foreign)?, 9);
    world.insert_now(foreign, Health(1))?;
    world.set_authority_check(AuthorityCheck::Remote)?;
    let refused_before = world.status()?.authority_refused;
    for entity in [mine, foreign, predicted] {
        heal(world, &mut sink, entity);
    }
    assert_eq!(health(world, mine)?, 9);
    assert_eq!(health(world, foreign)?, 1, "the authority's value stands");
    assert_eq!(health(world, predicted)?, 9, "predicted here: written");
    assert_eq!(world.status()?.authority_refused, refused_before + 1);
    assert_eq!(sink.done, 4, "a refusal is no failure of the action");
    Ok(())
}

#[test]
fn a_game_action_writes_without_allocating() -> Outcome {
    let registry = game_registry()?;
    let mut sink = CountingSink::new(&registry, IdSource::new(SessionSeed(0x19), 0)?);
    let mut bench = Bench::new()?;
    let world = &mut bench.world;
    world.set_local_machine(MachineId(1))?;
    let mine = owned(world, 1, false)?;
    world.set_authority_check(AuthorityCheck::Remote)?;
    // Warmed up: the first calls may make what the gate keeps between calls.
    for _ in 0..2 {
        run_sent::<game::HealCommand>(
            &HealArgs {
                entity: mine,
                health: 3,
            },
            world,
            &mut sink,
        );
    }
    let allocations = allocations_of!(|| {
        for health in 0..64 {
            run_sent::<game::HealCommand>(
                &HealArgs {
                    entity: mine,
                    health,
                },
                world,
                &mut sink,
            );
        }
    });
    assert_eq!(
        allocations, 0,
        "a value written by a game action allocates nothing"
    );
    assert_eq!(health(world, mine)?, 63);
    Ok(())
}

/// A component no world of the tests declares.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, t3dd_ecs::Component)]
#[reflect(name = "game.unheld")]
struct Unheld;

/// A read of `PlayWorld::holds`: whether the entity holds the type, or the code of the refusal.
type Held = Result<bool, t3dd_base::ErrorCode>;

/// What `PlayWorld::holds` reads of `entity` on `view`.
fn holds<T: Component>(view: &dyn t3dd_command::WorldRead, entity: EntityHandle) -> Held {
    PlayWorld::holds::<T>(Some(view), entity).map_err(|refused| refused.code())
}

/// The four cases, read on `view`: a live entity that has the type, one that has it not, a
/// reference that names nothing any more, a type the world does not declare.
fn four_cases(
    view: &dyn t3dd_command::WorldRead,
    healthy: EntityHandle,
    gone: EntityHandle,
) -> [Held; 4] {
    [
        holds::<Health>(view, healthy),
        holds::<Visible>(view, healthy),
        holds::<Health>(view, gone),
        holds::<Unheld>(view, healthy),
    ]
}

#[test]
fn holds_reads_the_same_on_the_world_and_on_a_share() -> Outcome {
    let mut bench = Bench::new()?;
    let world = &mut bench.world;
    let healthy = world.create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    let gone = world.create_now(&mut ReflectedValues(&[(Health::DECL, &Health(2))]))?;
    world.destroy_now(gone)?;
    let expected = [
        Ok(true),
        Ok(false),
        Err(t3dd_command::codes::STALE_REFERENCE),
        Ok(false),
    ];
    assert_eq!(four_cases(&*world, healthy, gone), expected, "on the world");
    let share: StorageShare = world.storage_binding()?.share();
    assert_eq!(four_cases(&share, healthy, gone), expected, "on a share");
    Ok(())
}
