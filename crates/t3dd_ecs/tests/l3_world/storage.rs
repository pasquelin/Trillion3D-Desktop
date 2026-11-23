//! The storage: chunks, removal by swap, switches, keyed stores, groups, links, reserve and
//! trim, and what a frame never allocates.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_ecs::{EcsError, EntityHandle, World};

use crate::support::{
    Follows, Holds, Leash, Mood, Nothing, One, Outcome, Position, Rank, Two, Velocity, Visible,
    Zone, at, facts, position_of, rules_with_chunk, test_types, test_world,
};

/// Creates `count` entities with a position equal to their rank.
fn populate(world: &mut World, count: u16) -> Result<Vec<EntityHandle>, EcsError> {
    (0..count)
        .map(|rank| world.create_now(&mut One(Some(at(f32::from(rank))))))
        .collect()
}

/// A rank or a key small enough to be a float exactly.
fn float(value: impl TryInto<u16>) -> Result<f32, EcsError> {
    value.try_into().map(f32::from).map_err(|_| EcsError::Full)
}

#[test]
fn chunks_grow_by_one_and_removal_by_swap_keeps_rows_dense() -> Outcome {
    // 4 KiB chunks of 12-byte rows: 256 rows each.
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let entities = populate(&mut world, 1000)?;
    let place = world.place(*entities.get(999).ok_or("a thousand")?)?;
    assert_eq!(place.block.0, 3);
    assert_eq!(place.row_in_block, 999 - 3 * 256);
    assert_eq!(world.status()?.chunks, 4);
    // Destroy every third entity: the last rows fill the holes, the rows stay dense.
    let mut kept = Vec::new();
    for (rank, entity) in entities.iter().enumerate() {
        if rank % 3 == 0 {
            world.destroy_now(*entity)?;
        } else {
            kept.push((rank, *entity));
        }
    }
    let mut ranks: Vec<u32> = kept
        .iter()
        .map(|(_, entity)| world.place(*entity).map(|place| place.rank))
        .collect::<Result<_, _>>()?;
    ranks.sort_unstable();
    let expected: Vec<u32> = (0..u32::try_from(kept.len())?).collect();
    assert_eq!(ranks, expected);
    for (rank, entity) in &kept {
        assert_eq!(position_of(&world, *entity)?, at(float(*rank)?));
    }
    // The emptied chunks are kept in reserve: the count of chunks does not drop.
    assert_eq!(world.status()?.chunks, 4);
    Ok(())
}

#[test]
fn switches_flip_without_moving_and_follow_the_row() -> Outcome {
    let mut world = test_world()?;
    let visible = world.types().key_of::<Visible>().ok_or("visible")?;
    let entities: Vec<EntityHandle> = (0..5)
        .map(|_| world.create_now(&mut Two(Some(at(0.0)), Some(Visible))))
        .collect::<Result<_, _>>()?;
    let target = *entities.get(4).ok_or("five")?;
    assert!(world.is_enabled(target, visible)?);
    let before = world.place(target)?;
    assert!(world.set_enabled_now(target, visible, false)?);
    assert!(!world.set_enabled_now(target, visible, false)?);
    assert_eq!(world.place(target)?, before);
    // The row moves into a hole, and into another archetype: its switch goes with it.
    world.destroy_now(*entities.first().ok_or("five")?)?;
    assert!(!world.is_enabled(target, visible)?);
    world.insert_now(target, Velocity::default())?;
    assert!(!world.is_enabled(target, visible)?);
    let other = *entities.get(1).ok_or("five")?;
    assert!(world.is_enabled(other, visible)?);
    let position = world.types().key_of::<Position>().ok_or("position")?;
    assert_eq!(world.is_enabled(other, position), Err(EcsError::NotToggle));
    Ok(())
}

#[test]
fn keyed_component_moves_no_entity() -> Outcome {
    let mut world = test_world()?;
    let entity = world.create_now(&mut One(Some(at(1.0))))?;
    let mood = world.types().key_of::<Mood>().ok_or("mood")?;
    let before = world.place(entity)?;
    world.insert_now(entity, Mood { level: 0.25 })?;
    assert_eq!(world.place(entity)?, before);
    assert!(world.has(entity, mood)?);
    assert_eq!(world.status()?.keyed_values, 1);
    world.remove_now(entity, mood)?;
    assert!(!world.has(entity, mood)?);
    world.insert_now(entity, Mood { level: 0.5 })?;
    world.destroy_now(entity)?;
    assert_eq!(world.status()?.keyed_values, 0);
    Ok(())
}

#[test]
fn groups_order_the_rows_by_their_key() -> Outcome {
    let mut world = test_world()?;
    let zones = [3_u32, 1, 2, 1, 3, 1];
    let entities: Vec<EntityHandle> = zones
        .iter()
        .map(|zone| world.create_now(&mut Two(Some(at(float(*zone)?)), Some(Zone(*zone)))))
        .collect::<Result<_, EcsError>>()?;
    let rank_of =
        |world: &World, entity: &EntityHandle| world.place(*entity).map(|place| place.rank);
    // The rows of zone 1 come first, then 2, then 3, each in the order of creation.
    let ranks: Vec<u32> = entities
        .iter()
        .map(|entity| rank_of(&world, entity))
        .collect::<Result<_, _>>()?;
    assert_eq!(ranks, vec![4, 0, 3, 1, 5, 2]);
    let archetype = world.place(*entities.first().ok_or("six")?)?.archetype;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let mut groups = Vec::new();
    share.groups(archetype, &mut |key, rows| groups.push((key, rows)))?;
    assert_eq!(groups, vec![(1, 3), (2, 1), (3, 2)]);
    drop(share);
    drop(binding);
    // A new value of the key moves the row to its group: a change of structure.
    world.insert_now(*entities.get(1).ok_or("six")?, Zone(9))?;
    assert_eq!(rank_of(&world, entities.get(1).ok_or("six")?)?, 5);
    for (zone, entity) in zones.iter().zip(&entities) {
        assert_eq!(position_of(&world, *entity)?, at(float(*zone)?));
    }
    Ok(())
}

#[test]
fn groups_cost_nothing_when_unused() -> Outcome {
    let mut world = test_world()?;
    let entities = populate(&mut world, 300)?;
    let archetype = world.place(*entities.first().ok_or("entities")?)?.archetype;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let mut groups = Vec::new();
    share.groups(archetype, &mut |key, rows| groups.push((key, rows)))?;
    // One group, of key zero: no table of groups to search, no partial chunk per group.
    assert_eq!(groups, vec![(0, 300)]);
    drop(share);
    drop(binding);
    for (rank, entity) in (0_u32..).zip(&entities) {
        assert_eq!(world.place(*entity)?.rank, rank);
    }
    Ok(())
}

#[test]
fn relation_inverse_index_exact() -> Outcome {
    let mut world = test_world()?;
    let holds = world.types().key_of::<Holds>().ok_or("holds")?;
    let target = world.create_now(&mut Nothing)?;
    let other = world.create_now(&mut Nothing)?;
    let sources: Vec<EntityHandle> = (0..100)
        .map(|_| world.create_now(&mut Nothing))
        .collect::<Result<_, _>>()?;
    for source in &sources {
        world.relate_now(holds, *source, target, &Holds)?;
        world.relate_now(holds, *source, other, &Holds)?;
    }
    let list = |world: &World, target: EntityHandle| -> Result<Vec<EntityHandle>, EcsError> {
        let mut found = Vec::new();
        world.for_each_source(holds, target, &mut |source, _| found.push(source))?;
        Ok(found)
    };
    assert_eq!(list(&world, target)?, sources);
    // Undo every even link to the target; destroy every fifth source.
    for (rank, source) in sources.iter().enumerate() {
        if rank % 2 == 0 {
            assert!(world.unrelate_now(holds, *source, target)?);
        }
    }
    for (rank, source) in sources.iter().enumerate() {
        if rank % 5 == 0 {
            world.destroy_now(*source)?;
        }
    }
    let mut expected: Vec<EntityHandle> = sources
        .iter()
        .enumerate()
        .filter(|(rank, _)| rank % 2 == 1 && rank % 5 != 0)
        .map(|(_, source)| *source)
        .collect();
    let mut found = list(&world, target)?;
    found.sort_unstable();
    expected.sort_unstable();
    assert_eq!(found, expected);
    let mut targets = Vec::new();
    world.for_each_target(
        holds,
        *sources.get(1).ok_or("sources")?,
        &mut |target, _| targets.push(target),
    )?;
    assert_eq!(targets, vec![target, other]);
    Ok(())
}

#[test]
fn relation_does_not_fragment_archetypes() -> Outcome {
    let mut world = test_world()?;
    let holds = world.types().key_of::<Holds>().ok_or("holds")?;
    let entities = populate(&mut world, 50)?;
    let archetypes = world.status()?.archetypes;
    let places: Vec<_> = entities
        .iter()
        .map(|entity| world.place(*entity))
        .collect::<Result<_, _>>()?;
    for pair in entities.windows(2) {
        if let [source, target] = pair {
            world.relate_now(holds, *source, *target, &Holds)?;
        }
    }
    assert_eq!(world.status()?.archetypes, archetypes);
    assert_eq!(world.status()?.links, 49);
    for (entity, place) in entities.iter().zip(&places) {
        assert_eq!(world.place(*entity)?, *place);
    }
    Ok(())
}

#[test]
fn links_cleaned_when_their_target_dies() -> Outcome {
    let mut world = test_world()?;
    let types = world.types().clone();
    let leash = types.key_of::<Leash>().ok_or("leash")?;
    let follows = types.key_of::<Follows>().ok_or("follows")?;
    let holds = types.key_of::<Holds>().ok_or("holds")?;
    let target = world.create_now(&mut Nothing)?;
    let dog = world.create_now(&mut Nothing)?;
    let holder = world.create_now(&mut Nothing)?;
    world.relate_now(leash, dog, target, &Leash)?;
    world.relate_now(holds, holder, target, &Holds)?;
    // One target only: a second link replaces the first.
    let post = world.create_now(&mut Nothing)?;
    world.relate_now(leash, dog, post, &Leash)?;
    world.relate_now(leash, dog, target, &Leash)?;
    let mut leashed = Vec::new();
    world.for_each_target(leash, dog, &mut |target, _| leashed.push(target))?;
    assert_eq!(leashed, vec![target]);
    world.destroy_now(target)?;
    // Kept dangling for the leash, removed for the holder.
    let mut leashed = Vec::new();
    world.for_each_target(leash, dog, &mut |target, _| leashed.push(target))?;
    assert_eq!(leashed, vec![EntityHandle::DANGLING]);
    let mut held = Vec::new();
    world.for_each_target(holds, holder, &mut |target, _| held.push(target))?;
    assert!(held.is_empty());
    // A cycle in cascade: each entity destroyed once.
    let first = world.create_now(&mut Nothing)?;
    let second = world.create_now(&mut Nothing)?;
    world.relate_now(follows, first, second, &Follows)?;
    world.relate_now(follows, second, first, &Follows)?;
    world.destroy_now(first)?;
    assert!(!world.contains(first));
    assert!(!world.contains(second));
    assert!(world.contains(dog) && world.contains(holder));
    Ok(())
}

#[test]
fn ordered_relation_keeps_the_order_of_its_key() -> Outcome {
    let mut world = test_world()?;
    let rank = world.types().key_of::<Rank>().ok_or("rank")?;
    let parent = world.create_now(&mut Nothing)?;
    let children: Vec<EntityHandle> = (0..6)
        .map(|_| world.create_now(&mut Nothing))
        .collect::<Result<_, _>>()?;
    for (child, key) in children.iter().zip([5_u32, 1, 3, 1, 0, 4]) {
        world.relate_now(rank, *child, parent, &Rank(key))?;
    }
    let mut order = Vec::new();
    world.for_each_source(rank, parent, &mut |child, _| order.push(child))?;
    let expected: Vec<EntityHandle> = [4_usize, 1, 3, 2, 5, 0]
        .iter()
        .filter_map(|at| children.get(*at).copied())
        .collect();
    assert_eq!(order, expected);
    Ok(())
}

#[test]
fn trim_gives_back_the_spare_chunks_past_the_reserve() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let entities = populate(&mut world, 1024)?;
    let full = world.status()?.resident_bytes;
    for entity in &entities {
        world.destroy_now(*entity)?;
    }
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert!(report.total_bytes() > 0);
    let trimmed = world.status()?.resident_bytes;
    assert!(trimmed < full, "{trimmed} < {full}");
    // What is kept still serves: the population comes back.
    populate(&mut world, 1024)?;
    Ok(())
}

/// A world of 4 KiB chunks where memory never returns to the system, under `budget`, whose
/// 1024 entities were all destroyed: its chunks emptied, still held.
fn emptied_world(budget: u64) -> Result<World, EcsError> {
    let mut facts = facts(Some(128 * 1024));
    facts.returns_to_system = false;
    facts.memory_budget_bytes = budget;
    let mut rules = t3dd_ecs::EcsRules::with_rules(facts);
    rules.chunk_target_bytes = 4096;
    let mut world = World::new(&test_types()?, &rules)?;
    for entity in populate(&mut world, 1024)? {
        world.destroy_now(entity)?;
    }
    Ok(world)
}

#[test]
fn trim_keeps_reserve_when_memory_never_shrinks() -> Outcome {
    // Under the budget: nothing would return to the system, so the reserve is kept.
    let mut world = emptied_world(u64::MAX)?;
    let before = world.status()?.resident_bytes;
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert_eq!(report.total_bytes(), 0);
    assert_eq!(world.status()?.resident_bytes, before);
    assert_eq!(world.status()?.trim_kept_bytes, before);
    // Far past the budget: everything past the spare chunks of each column goes back.
    let mut world = emptied_world(1)?;
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    let floor = world.status()?.resident_bytes;
    assert!(report.total_bytes() >= before - floor);
    assert!(floor < before);
    assert_eq!(world.status()?.trim_kept_bytes, floor);
    // Between the two: only what passes the budget goes back, the rest of the reserve stays.
    let budget = floor + (before - floor) / 2;
    let mut world = emptied_world(budget)?;
    assert_eq!(world.status()?.resident_bytes, before);
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    let after = world.status()?.resident_bytes;
    assert!(
        after <= budget,
        "{after} bytes held past a budget of {budget}"
    );
    assert!(
        after > floor,
        "the whole reserve was given back: {after} bytes left"
    );
    assert_eq!(report.total_bytes(), before - after);
    assert_eq!(world.status()?.trim_kept_bytes, after);
    Ok(())
}

#[test]
fn world_blocks_counted_in_their_accounts() -> Outcome {
    let storage = t3dd_alloc::declare_account(t3dd_ecs::STORAGE_ACCOUNT)?;
    let entities = t3dd_alloc::declare_account(t3dd_ecs::ENTITIES_ACCOUNT)?;
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    populate(&mut world, 1000)?;
    let mood = world.create_now(&mut Nothing)?;
    world.insert_now(mood, Mood { level: 3.0 })?;
    // Other worlds of the tests count in the same accounts at the same time: what this one
    // holds is a floor of what they show.
    let status = world.status()?;
    assert!(storage.stats().blocks >= status.chunks);
    assert!(storage.stats().reserved_bytes > 0);
    assert!(entities.stats().blocks >= 1);
    assert_eq!(storage.stats().name, "ecs.storage");
    assert_eq!(entities.stats().name, "ecs.entities");
    Ok(())
}

#[test]
fn reserved_rows_make_no_chunk_later() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    world.reserve_rows(&[position], 1024)?;
    let chunks = world.status()?.chunks;
    let mut refused = 0;
    let allocations = allocation_counter::measure(|| {
        for rank in 0..1024_u16 {
            if world
                .create_now(&mut One(Some(at(f32::from(rank)))))
                .is_err()
            {
                refused += 1;
            }
        }
    })
    .count_total;
    assert_eq!(refused, 0);
    assert_eq!(world.status()?.entities, 1024);
    assert_eq!(world.status()?.chunks, chunks);
    // The table of the entities grows by one block, once.
    assert!(allocations <= 1, "{allocations} allocations");
    Ok(())
}

#[test]
fn steady_state_allocates_nothing() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let visible = world.types().key_of::<Visible>().ok_or("visible")?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    // Warm up: a population that oscillates around the edge of a chunk.
    let base = populate(&mut world, 250)?;
    let cycle = |world: &mut World| -> Result<(), EcsError> {
        let mut born = [EntityHandle::DANGLING; 20];
        for (rank, slot) in (0_u16..).zip(born.iter_mut()) {
            *slot = world.create_now(&mut Two(Some(at(f32::from(rank))), Some(Visible)))?;
        }
        for entity in &born {
            world.set_enabled_now(*entity, visible, false)?;
            world.insert_now(*entity, Velocity::default())?;
            world.insert_now(*entity, Mood { level: 1.0 })?;
        }
        for entity in &born {
            world.destroy_now(*entity)?;
        }
        for entity in &base {
            drop(world.read_reflected(*entity, position)?);
        }
        Ok(())
    };
    cycle(&mut world)?;
    cycle(&mut world)?;
    let mut outcome = Ok(());
    let allocations = allocation_counter::measure(|| outcome = cycle(&mut world)).count_total;
    outcome?;
    assert_eq!(allocations, 0);
    Ok(())
}
