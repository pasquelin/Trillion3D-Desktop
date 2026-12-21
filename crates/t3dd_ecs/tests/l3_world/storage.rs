//! The storage: chunks, removal by swap, switches, keyed stores, groups, links, reserve and
//! trim, and what a frame never allocates.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::test_support::log_held;
use t3dd_ecs::{ArchetypeId, EcsError, EntityHandle, GroupKey, World};

use crate::support::{
    Follows, Holds, Leash, Mood, Nothing, One, Position, Rank, Two, Velocity, Visible, Zone, at,
    reflected, rules_with_chunk, test_types, test_world,
};

/// The size of a row of `Position`.
const POSITION_BYTES: u64 = 12;
/// The size of an entity in the list of the entities of a chunk.
const HANDLE_BYTES: u64 = 8;

/// The bytes the structure log (lot L4) takes to make room for `records` records, measured on
/// a world of its own: its records, each in both rings since each may be a removal
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md amendment 31 point 45), and the mark of a segment, at most.
fn log_room(records: u32) -> Result<u64, EcsError> {
    let mut witness = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let before = witness.status()?.resident_bytes;
    witness.reserve_log(records)?;
    let room = witness.status()?.resident_bytes - before;
    // The format of a record, 16 bytes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9), in both rings, and the mark of
    // a segment: the witness never makes more room than that.
    assert!(
        room <= u64::from(records) * 2 * 16 + 256,
        "{room} bytes for {records} records"
    );
    Ok(room)
}

/// Creates `count` entities with a position equal to their rank.
fn populate(world: &mut World, count: u16) -> Result<Vec<EntityHandle>, EcsError> {
    (0..count)
        .map(|rank| world.create_now(&mut One(Some(at(f32::from(rank))))))
        .collect()
}

/// The groups of `archetype`, by key, with their count of rows, read through a share.
fn groups_of(world: &World, archetype: ArchetypeId) -> Result<Vec<(u128, u32)>, EcsError> {
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let mut groups = Vec::new();
    share
        .layouts()?
        .groups(archetype, &mut |key, rows| groups.push((key, rows)))?;
    Ok(groups)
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
        let value = u16::try_from(*rank)?;
        assert_eq!(
            reflected::<Position>(&world, *entity)?,
            at(f32::from(value))
        );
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
    let zones = [3_u16, 1, 2, 1, 3, 1];
    let entities: Vec<EntityHandle> = zones
        .iter()
        .map(|zone| {
            world.create_now(&mut Two(
                Some(at(f32::from(*zone))),
                Some(Zone(u32::from(*zone))),
            ))
        })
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
    assert_eq!(groups_of(&world, archetype)?, vec![(1, 3), (2, 1), (3, 2)]);
    // A new value of the key moves the row to its group: a change of structure.
    world.insert_now(*entities.get(1).ok_or("six")?, Zone(9))?;
    assert_eq!(rank_of(&world, entities.get(1).ok_or("six")?)?, 5);
    for (zone, entity) in zones.iter().zip(&entities) {
        assert_eq!(
            reflected::<Position>(&world, *entity)?,
            at(f32::from(*zone))
        );
    }
    Ok(())
}

#[test]
fn ranks_follow_the_groups_as_they_come_and_go() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    // Eight groups of 100 rows, made in a mixed order.
    let mut entities = Vec::new();
    for round in 0..100_u16 {
        for zone in [5_u32, 2, 7, 0, 3, 6, 1, 4] {
            let entity =
                world.create_now(&mut Two(Some(at(f32::from(round))), Some(Zone(zone))))?;
            entities.push((zone, entity));
        }
    }
    // A group leaves, another loses half its rows.
    let mut sixth = 0;
    for (zone, entity) in &entities {
        if *zone == 6 {
            sixth += 1;
        }
        if *zone == 3 || (*zone == 6 && sixth % 2 == 0) {
            world.destroy_now(*entity)?;
        }
    }
    let mut ranks: Vec<(u32, u32)> = Vec::new();
    for (zone, entity) in &entities {
        if world.contains(*entity) {
            ranks.push((world.place(*entity)?.rank, *zone));
        }
    }
    ranks.sort_unstable();
    // Every rank once, from zero, and the zones in their order.
    for (expected, (rank, _)) in (0_u32..).zip(&ranks) {
        assert_eq!(*rank, expected);
    }
    assert!(ranks.windows(2).all(|pair| match pair {
        [(_, first), (_, second)] => first <= second,
        _ => true,
    }));
    assert_eq!(ranks.len(), 650);
    Ok(())
}

#[test]
fn groups_cost_nothing_when_unused() -> Outcome {
    let mut world = test_world()?;
    let entities = populate(&mut world, 300)?;
    let archetype = world.place(*entities.first().ok_or("entities")?)?.archetype;
    // One group, of key zero: no table of groups to search, no partial chunk per group.
    assert_eq!(groups_of(&world, archetype)?, vec![(0, 300)]);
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
    // The bytes of the world but its structure log, which keeps the record of each destruction
    // out of a step, in both of its rings (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md amendment 31 point 45).
    let full = world.status()?.resident_bytes - log_held(&world)?;
    for entity in &entities {
        world.destroy_now(*entity)?;
    }
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert!(report.total_bytes() > 0);
    let log = log_held(&world)?;
    let trimmed = world.status()?.resident_bytes - log;
    assert!(trimmed < full, "{trimmed} < {full}");
    // The log itself stays bounded: what it keeps of the 1024 creations and destructions, the
    // destructions in both rings, and its table.
    let kept = log_room(2 * 1024)?;
    assert!(log <= kept, "{log} bytes held by the log, past {kept}");
    // What is kept still serves: the population comes back.
    populate(&mut world, 1024)?;
    Ok(())
}

/// A world of 4 KiB chunks where memory never returns to the system, under `budget`, whose
/// 1024 entities were all destroyed: its chunks emptied, still held.
fn emptied_world(budget: u64) -> Result<World, EcsError> {
    let mut facts = t3dd_ecs::test_support::test_facts();
    facts.returns_to_system = false;
    facts.memory_budget_bytes = budget;
    let mut rules = t3dd_ecs::EcsRules::with_rules(facts);
    rules.chunk_target_bytes = Some(4096);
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
    assert!(floor < before);
    assert!(report.total_bytes() >= before - floor);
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
fn reserved_rows_make_no_chunk_later() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    // The rows, and the records of their creations in the structure log (lot L4): one reserve.
    world.reserve_rows(&[position], 1024, None)?;
    let chunks = world.status()?.chunks;
    let mut refused = 0;
    let allocations = allocations_of!(|| {
        for rank in 0..1024_u16 {
            if world
                .create_now(&mut One(Some(at(f32::from(rank)))))
                .is_err()
            {
                refused += 1;
            }
        }
    });
    assert_eq!(refused, 0);
    assert_eq!(world.status()?.entities, 1024);
    assert_eq!(world.status()?.chunks, chunks);
    // The table of the entities grows by one block, once.
    assert!(allocations <= 1, "{allocations} allocations");
    // On an archetype that holds rows already: its group grows without any allocation.
    world.reserve_rows(&[position], 1024, None)?;
    let allocations = allocations_of!(|| {
        for rank in 0..1024_u16 {
            if world
                .create_now(&mut One(Some(at(f32::from(rank)))))
                .is_err()
            {
                refused += 1;
            }
        }
    });
    assert_eq!(refused, 0);
    assert_eq!(world.status()?.entities, 2048);
    assert_eq!(allocations, 0, "{allocations} allocations");
    Ok(())
}

#[test]
fn reserved_rows_of_a_group_allocate_nothing() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let zone = world.types().key_of::<Zone>().ok_or("zone")?;
    // The archetype holds a group already; the reserve names two new ones, one after the
    // other: each keeps its own room.
    world.create_now(&mut Two(Some(at(0.0)), Some(Zone(1))))?;
    world.reserve_rows(&[position, zone], 1024, Some(Zone(5).group_value()))?;
    world.reserve_rows(&[position, zone], 1024, Some(Zone(7).group_value()))?;
    let mut refused = 0;
    let allocations = allocations_of!(|| {
        for zone in [5, 7] {
            for rank in 0..1024_u16 {
                if world
                    .create_now(&mut Two(Some(at(f32::from(rank))), Some(Zone(zone))))
                    .is_err()
                {
                    refused += 1;
                }
            }
        }
    });
    assert_eq!(refused, 0);
    assert_eq!(allocations, 0, "{allocations} allocations");
    Ok(())
}

#[test]
fn reserve_refuses_a_group_that_does_not_fit_the_archetype() -> Outcome {
    let mut world = test_world()?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let zone = world.types().key_of::<Zone>().ok_or("zone")?;
    let archetypes = world.status()?.archetypes;
    // A grouped archetype without a group, a group for an archetype without a group key.
    assert_eq!(
        world.reserve_rows(&[position, zone], 64, None),
        Err(EcsError::WrongType)
    );
    assert_eq!(
        world.reserve_rows(&[position], 64, Some(3)),
        Err(EcsError::WrongType)
    );
    assert_eq!(world.status()?.archetypes, archetypes);
    Ok(())
}

#[test]
fn refused_trim_gives_back_nothing_by_halves() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    // Two archetypes emptied: positions alone, then positions and velocities.
    for entity in populate(&mut world, 1024)? {
        world.destroy_now(entity)?;
    }
    for rank in 0..1024_u16 {
        let entity = world.create_now(&mut Two(
            Some(at(f32::from(rank))),
            Some(Velocity::default()),
        ))?;
        world.destroy_now(entity)?;
    }
    let before = world.status()?.resident_bytes;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let held = share.read_store(velocity)?;
    // A column of the second archetype is read: nothing goes back, not even the chunks of the
    // first archetype, checked before it.
    let mut report = TrimReport::new();
    assert_eq!(world.trim(TrimScope::All, &mut report), Err(EcsError::Busy));
    assert_eq!(world.status()?.resident_bytes, before);
    drop(held);
    drop(share);
    drop(binding);
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert!(world.status()?.resident_bytes < before);
    Ok(())
}

#[test]
fn reserve_after_trim_takes_back_only_what_it_needs() -> Outcome {
    // Chunks of 256 rows of `Position`.
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for entity in populate(&mut world, 4096)? {
        world.destroy_now(entity)?;
    }
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    let trimmed = world.status()?.resident_bytes;
    // Room for 64 rows: the one chunk kept in reserve serves; the 15 given back stay so. The
    // reserve makes room for the records of their creations in the structure log too (lot
    // L4), as much as a world of its own takes for them.
    world.reserve_rows(&[position], 64, None)?;
    let reserved = world.status()?.resident_bytes;
    let chunk = 256 * (POSITION_BYTES + HANDLE_BYTES);
    assert!(
        reserved < trimmed + chunk + log_room(64)?,
        "{reserved} bytes after the reserve, {trimmed} after the trim"
    );
    // Room for 512 rows more, on top of the 64 promised: two chunks taken back, not the
    // fifteen.
    world.reserve_rows(&[position], 512, None)?;
    let more = world.status()?.resident_bytes;
    assert!(
        more >= trimmed + 2 * chunk && more < trimmed + 3 * chunk + log_room(64 + 512)?,
        "{more}"
    );
    Ok(())
}

#[test]
fn steady_state_allocates_nothing() -> Outcome {
    let mut world = World::new(&test_types()?, &rules_with_chunk(4096, 64))?;
    let visible = world.types().key_of::<Visible>().ok_or("visible")?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let holds = world.types().key_of::<Holds>().ok_or("holds")?;
    // Warm up: a population that oscillates around the edge of a chunk.
    let base = populate(&mut world, 250)?;
    let grouped: Vec<EntityHandle> = (0..20_u32)
        .map(|rank| world.create_now(&mut Two(Some(at(0.0)), Some(Zone(rank % 2)))))
        .collect::<Result<_, _>>()?;
    let archetype = world.place(*base.first().ok_or("base")?)?.archetype;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let cycle = |world: &mut World| -> Result<(), EcsError> {
        let mut born = [EntityHandle::DANGLING; 20];
        for (rank, slot) in (0_u16..).zip(born.iter_mut()) {
            *slot = world.create_now(&mut Two(Some(at(f32::from(rank))), Some(Visible)))?;
        }
        for entity in &born {
            world.set_enabled_now(*entity, visible, false)?;
            world.insert_now(*entity, Velocity::default())?;
            world.insert_now(*entity, Mood { level: 1.0 })?;
            world.remove_now(*entity, velocity)?;
        }
        // Links made and undone.
        for pair in born.windows(2) {
            if let [source, target] = pair {
                world.relate_now(holds, *source, *target, &Holds)?;
            }
        }
        for pair in born.windows(2) {
            if let [source, target] = pair {
                world.unrelate_now(holds, *source, *target)?;
            }
        }
        // Rows that change group, and back.
        for (rank, entity) in (0_u32..).zip(&grouped) {
            world.insert_now(*entity, Zone((rank + 1) % 2))?;
        }
        for (rank, entity) in (0_u32..).zip(&grouped) {
            world.insert_now(*entity, Zone(rank % 2))?;
        }
        for entity in &born {
            world.destroy_now(*entity)?;
        }
        for entity in &base {
            drop(world.read_reflected(*entity, position)?);
        }
        // The path of a task: a store, the layouts, a chunk to read and one to write.
        {
            let store = share.read_store(position)?;
            let layouts = share.layouts()?;
            let mut first = None;
            layouts.blocks(archetype, &mut |block, _| {
                first.get_or_insert(block);
            })?;
            let block = first.ok_or(EcsError::NoSuchRow)?;
            drop(store.block::<Position>(archetype, block)?);
            let mut written = store.block_mut::<Position>(archetype, block, WorldVersion(0))?;
            if let Some(row) = written.first_mut() {
                row.x += 0.0;
            }
        }
        Ok(())
    };
    cycle(&mut world)?;
    cycle(&mut world)?;
    // What this proves: a cycle of the storage allocates nothing once room is made for it.
    // A world that never steps keeps its records out of a step in one segment of the
    // structure log (lot L4), up to `ecs.log.max_bytes`: its ring grows with them, so room is
    // made for the records of the cycle measured. The steady state of a world that steps, and
    // writes its log without a reserve, is proven by the lot L4
    // (`a_stepping_world_changes_its_structure_without_allocating`).
    world.reserve_log(1024)?;
    let mut outcome = Ok(());
    let allocations = allocations_of!(|| outcome = cycle(&mut world));
    outcome?;
    assert_eq!(allocations, 0);
    drop(share);
    drop(binding);
    Ok(())
}
