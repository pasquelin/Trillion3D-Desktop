//! The bench of the going back, shared by the programs of tests of `ecs.rollback`: the window
//! opened by the setting a track writes, and steps played as a track plays them, each closed by
//! the photo.

use core::cell::Cell;

use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_base::{HostKind, Rate, RateAnchor, TickIndex, TrackId};
use t3dd_ecs::change::{NodeSet, VersionRange};
use t3dd_ecs::rollback::{EcsRollbackSettings, RollbackScope};
use t3dd_ecs::{Component, EcsError, EntityHandle, StepTime, World};
use t3dd_settings::test_support::registry_of_sets;
use t3dd_settings::{FactSet, SettingValue};

/// Plays the step `tick` by the exclusive system `system`, run alone as a test runs a system:
/// the step of the track opened and closed first (the system run alone keeps its step), then
/// the system, then the photo.
pub fn step_by_system(
    world: &mut World,
    tick: u64,
    system: &'static t3dd_ecs::SystemDecl,
) -> Outcome {
    let range = open_step(world, tick)?;
    world.written_in(range, &NodeSet::with_capacity(1));
    world.run_system_alone(system)?;
    world.write_queued_now()?;
    world.capture_now()?;
    Ok(())
}

/// Fixed (test): the rate of the steps of the tests.
const RATE: Rate = Rate::whole(120);

/// Fixed (test): the versions of a step: its nodes.
const NODES: u64 = 4;

/// Opens the step `tick` of the track in `world`, at the rate of the tests: its versions.
fn open_step(world: &mut World, tick: u64) -> Result<VersionRange, EcsError> {
    let range = VersionRange::after(world.version(), NODES);
    world.open_step(
        range,
        StepTime {
            tick: TickIndex(tick),
            anchor: RateAnchor::at_birth(RATE),
            variable_step: false,
        },
    )?;
    Ok(range)
}

/// Opens the window of `world` at `window` steps in `scope`: the setting written as a track
/// that turns predicting writes it, then the scope set.
pub fn open_window(world: &mut World, window: u64, scope: RollbackScope) -> Outcome {
    open_window_with(
        world,
        &[(
            EcsRollbackSettings::WINDOW_TICKS_NAME,
            SettingValue::Unsigned(window),
        )],
        scope,
    )?;
    assert_eq!(u64::from(world.rollback_window()), window);
    Ok(())
}

/// Opens the window of `world` in `scope` with the settings `values` of the set
/// `ecs.rollback` written, as a track that turns predicting writes them.
pub fn open_window_with(
    world: &mut World,
    values: &[(&'static str, SettingValue)],
    scope: RollbackScope,
) -> Outcome {
    open_window_on(world, values, FactSet::new(), scope)
}

/// `open_window_with`, on a machine that says `facts`.
pub fn open_window_on(
    world: &mut World,
    values: &[(&'static str, SettingValue)],
    facts: FactSet,
    scope: RollbackScope,
) -> Outcome {
    let mut registry = registry_of_sets(
        HostKind::Game,
        &[("ecs", EcsRollbackSettings::DECL)],
        facts,
        Some(values),
    )?;
    let copies = registry.track_born(TrackId::MAIN, None, None);
    world.install_settings(copies, registry.decl_index())?;
    world.set_rollback_scope(scope)?;
    Ok(())
}

thread_local! {
    /// The allocations of the last photo `step` made on this thread.
    static LAST_PHOTO_ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

/// The allocations of the photo of the last step played by `step`, on this thread.
pub fn last_photo_allocations() -> u64 {
    LAST_PHOTO_ALLOCATIONS.with(Cell::get)
}

/// Plays the step `tick` in `world`: opened, `play` run in its first node, its deferred changes
/// applied, its photo taken, then closed.
pub fn step(
    world: &mut World,
    tick: u64,
    play: impl FnOnce(&mut World) -> Result<(), EcsError>,
) -> Outcome {
    let range = open_step(world, tick)?;
    world.enter_node(range.start.next())?;
    play(world)?;
    world.write_queued_now()?;
    let mut captured = Ok(());
    let allocations = allocations_of!(|| captured = world.capture_now());
    captured?;
    LAST_PHOTO_ALLOCATIONS.with(|last| last.set(allocations));
    let open = world.step().ok_or("no step open")?;
    world.written_in(open, &NodeSet::with_capacity(1));
    Ok(())
}

/// The component `T` of `entity`, if it has one.
pub fn read<T: Component + Copy>(world: &World, entity: EntityHandle) -> Outcome<Option<T>> {
    let key = world.types().key_of::<T>().ok_or("a type of the tests")?;
    if !world.contains(entity) || !world.has(entity, key)? {
        return Ok(None);
    }
    let value = world.read_reflected(entity, key)?;
    Ok(t3dd_reflect::value_as::<T>(&*value).copied())
}
